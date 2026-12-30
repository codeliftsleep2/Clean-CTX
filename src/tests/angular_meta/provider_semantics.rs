use crate::compression::Fidelity;
use crate::layers::meta::semantic::{SemanticEdge, SemanticRelation};
use crate::layers::meta::{AngularMetaLayer, MetaLayer};

fn edges(source: &str) -> Vec<SemanticEdge> {
    let captures = source
        .split("/* class */")
        .skip(1)
        .map(str::to_owned)
        .collect::<Vec<_>>();
    AngularMetaLayer::new().extract_semantic_edges(source, &captures, Fidelity::High, None)
}

fn production_edges(source: &str) -> Vec<SemanticEdge> {
    let (language, query) =
        crate::compression::language::language_for_extension("ts").expect("TypeScript language");
    let mut compiler = crate::ir::compiler::IRCompiler::new();
    compiler
        .compile_focused(
            source,
            "issue-138-provider-production",
            Some("C:/fixture/issue138.ts"),
            language,
            query,
            Fidelity::High,
            None,
            None,
        )
        .expect("TypeScript production compilation");
    let directly_projected = super::project(
        "C:/fixture/issue138.ts",
        source,
        "AuditModule",
        crate::angular_meta::decorators::ClassKind::Module,
    );
    assert!(
        directly_projected
            .iter()
            .any(|edge| { edge.relation == SemanticRelation::RegistersProvider }),
        "structured provider interpretation rejected the production fixture: {:?}",
        directly_projected
    );
    assert!(
        compiler.semantic_edges.iter().any(|edge| {
            matches!(
                edge.relation,
                SemanticRelation::RegistersProvider
                    | SemanticRelation::ProviderUsesClass
                    | SemanticRelation::ProviderUsesFactory
                    | SemanticRelation::ProviderUsesValue
            )
        }),
        "Angular registry integration dropped provider semantics: {:?}",
        compiler.semantic_edges
    );
    compiler.semantic_edges
}

fn has_edge(
    edges: &[SemanticEdge],
    relation: SemanticRelation,
    subject_type: &str,
    subject: &str,
    object_type: &str,
    object: &str,
) -> bool {
    edges.iter().any(|edge| {
        edge.relation == relation
            && edge.subject.entity_type == subject_type
            && edge.subject.name == subject
            && edge.object.entity_type == object_type
            && edge.object.name == object
    })
}

#[test]
fn provider_structural_authorities_are_joined() {
    let source = "import { NgModule } from '@angular/core'; class ApiClient {} @NgModule({ providers: [ApiClient] }) class AppModule {}";
    let language = crate::compression::language::safe_typescript_language().unwrap();
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).unwrap();
    let tree = parser.parse(source, None).unwrap();
    assert!(!tree.root_node().has_error(), "fixture must parse");
    let class = super::find_named_class(tree.root_node(), "AppModule", source.as_bytes())
        .expect("AppModule class authority");
    let providers = super::provider_array("standalone-typescript", source, class)
        .expect("Angular decorator/import/providers context authority");
    let mut cursor = providers.walk();
    let entry = providers
        .named_children(&mut cursor)
        .next()
        .expect("provider array entry");
    let binding = super::parse_provider(
        "standalone-typescript",
        source,
        tree.root_node(),
        entry,
        None,
        None,
    )
    .expect("provider token/strategy endpoint authority");
    assert_eq!(binding.token, "ApiClient");
    assert_eq!(binding.endpoint, "ApiClient");
}
#[test]
fn ngmodule_use_class_preserves_scope_token_and_implementation() {
    let source = r#"
import { Injectable, InjectionToken, NgModule } from '@angular/core';
const API = new InjectionToken<string>('API');
/* class */@Injectable() class ApiClient {}
/* class */@NgModule({ providers: [{ provide: API, useClass: ApiClient }] })
class AppModule {}
"#;
    let edges = edges(source);
    assert!(has_edge(
        &edges,
        SemanticRelation::RegistersProvider,
        "Module",
        "AppModule",
        "ProviderToken",
        "API",
    ));
    assert!(has_edge(
        &edges,
        SemanticRelation::ProviderUsesClass,
        "ProviderToken",
        "API",
        "ProviderClass",
        "ApiClient",
    ));
    assert!(!edges.iter().any(|edge| {
        edge.relation == SemanticRelation::Injects && edge.subject.name == "AppModule"
    }));
}

#[test]
fn provider_relations_reach_the_production_compiler_boundary() {
    let source = r#"
import { NgModule } from '@angular/core';
class AuditService {}
class AlternateService {}
const API_TOKEN = 'API_TOKEN';
@NgModule({ providers: [
  AuditService,
  { provide: API_TOKEN, useClass: AlternateService }
] })
export class AuditModule {}
"#;
    let edges = production_edges(source);
    assert!(has_edge(
        &edges,
        SemanticRelation::RegistersProvider,
        "Module",
        "AuditModule",
        "ProviderToken",
        "AuditService",
    ));
    assert!(has_edge(
        &edges,
        SemanticRelation::ProviderUsesClass,
        "ProviderToken",
        "API_TOKEN",
        "ProviderClass",
        "AlternateService",
    ));
}

#[test]
fn component_provider_strategies_remain_distinct() {
    let source = r#"
import { Component, InjectionToken } from '@angular/core';
const CLASS_TOKEN = new InjectionToken<object>('class');
const FACTORY_TOKEN = new InjectionToken<object>('factory');
const VALUE_TOKEN = new InjectionToken<number>('value');
class Implementation {}
function createImplementation() { return new Implementation(); }
/* class */@Component({
  selector: 'app-root',
  providers: [
    { provide: CLASS_TOKEN, useClass: Implementation },
    { provide: FACTORY_TOKEN, useFactory: createImplementation },
    { provide: VALUE_TOKEN, useValue: 7 }
  ]
})
class AppComponent {}
"#;
    let edges = edges(source);
    assert!(has_edge(
        &edges,
        SemanticRelation::ProviderUsesClass,
        "ProviderToken",
        "CLASS_TOKEN",
        "ProviderClass",
        "Implementation",
    ));
    assert!(has_edge(
        &edges,
        SemanticRelation::ProviderUsesFactory,
        "ProviderToken",
        "FACTORY_TOKEN",
        "ProviderFactory",
        "createImplementation",
    ));
    assert!(has_edge(
        &edges,
        SemanticRelation::ProviderUsesValue,
        "ProviderToken",
        "VALUE_TOKEN",
        "ProviderValue",
        "7",
    ));
}

#[test]
fn shorthand_provider_requires_and_reuses_declaration_authority() {
    let source = r#"
import { Injectable, NgModule } from '@angular/core';
/* class */@Injectable() class ApiClient {}
/* class */@NgModule({ providers: [ApiClient, MissingClient] }) class AppModule {}
"#;
    let edges = edges(source);
    assert!(has_edge(
        &edges,
        SemanticRelation::RegistersProvider,
        "Module",
        "AppModule",
        "ProviderToken",
        "ApiClient",
    ));
    assert!(!edges.iter().any(|edge| edge.object.name == "MissingClient"));
}

#[test]
fn provider_spelling_outside_proven_angular_decorator_is_negative() {
    let source = r#"
class Fake { static config = { providers: [{ provide: TOKEN, useClass: Impl }] }; }
/* class */class Plain {}
"#;
    let qualified_source = r#"
import { NgModule } from '@angular/core';
@NgModule(wrap({ providers: [{ provide: TOKEN, useClass: Impl }] }))
class NestedConfig {}
@NgModule(...options, { providers: [{ provide: TOKEN, useClass: Impl }] })
class ShiftedConfig {}
@NgModule({ providers: [{ provide: TOKEN, useClass: Impl }], providers() {} })
class CompetingProviders {}
class TOKEN {}
class Impl {}
@NgModule({ providers: [{ provide: TOKEN, useClass: Impl }] })
class Established {}
"#;
    let project = |owner| super::project(
        "C:/fixture/main.ts", qualified_source, owner, crate::angular_meta::decorators::ClassKind::Module,
    );
    for owner in ["NestedConfig", "ShiftedConfig", "CompetingProviders"] {
        assert!(project(owner).is_empty(), "{owner}");
    }
    assert!(project("Established").iter().any(|edge| edge.relation == SemanticRelation::RegistersProvider));
    assert!(edges(source).iter().all(|edge| {
        !matches!(
            edge.relation,
            SemanticRelation::RegistersProvider
                | SemanticRelation::ProviderUsesClass
                | SemanticRelation::ProviderUsesFactory
                | SemanticRelation::ProviderUsesValue
        )
    }));
}

#[test]
fn issue_192_local_provider_pairs_reuse_qualification_within_admission() {
    use crate::ir::typescript_resolution::TypeScriptAuthority;
    use crate::work_observations_af_perf_002 as work;

    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    crate::tests::angular_authority_fixture::install(root);
    let source = "import { NgModule } from '@angular/core'; class A {} class B {} class TokenA {} class TokenB {}
        @NgModule({ providers: [{ provide: TokenA, useClass: A }, { provide: TokenB, useClass: B }] }) export class AppModule {}
        @NgModule(...options, { providers: [{ provide: TokenA, useClass: A }] }) class ShiftedModule {}
        @NgModule(null, { providers: [{ provide: TokenA, useClass: A }] }) class LaterModule {}";
    let file = root.join("main.ts");
    std::fs::write(&file, source).unwrap();
    let authority = TypeScriptAuthority::capture_with_declaration_fields(
        &file, source, &[root.to_path_buf()], None,
        crate::angular_meta::module_metadata::declaration_fields(),
    );
    let position = crate::angular_meta::provider_position::Position::Ordinary;
    for owner in ["ShiftedModule", "LaterModule"] {
        assert!(crate::angular_meta::string_token_authority::provider_array_at(
            &authority, owner, position,
        ).is_none(), "{owner}");
    }
    let edges = super::project_with_authority(
        file.to_str().unwrap(),
        source,
        "AppModule",
        crate::angular_meta::decorators::ClassKind::Module,
        Some(&authority),
    );
    let (pairs, registrations): (Vec<_>, Vec<_>) = edges.into_iter()
        .filter(|edge| edge.subject.canonical.is_some() && edge.object.canonical.is_some())
        .partition(|edge| edge.relation == SemanticRelation::ProviderUsesClass);
    assert_eq!(pairs.len(), 2);
    assert_eq!(registrations.len(), 2);
    assert!(registrations.iter().all(|edge| edge.relation == SemanticRelation::RegistersProvider));

    work::reset();
    assert!(authority.admits_relation_evidence(&pairs));
    let distinct = work::snapshot();
    assert_eq!(distinct.angular_provider_pair_qualifications, 2);

    let mut mixed = registrations;
    mixed.extend(pairs.iter().cloned());
    mixed.extend(pairs);
    work::reset();
    assert!(authority.admits_relation_evidence(&mixed));
    let replayed = work::snapshot();
    assert_eq!(replayed.angular_provider_operand_selections, distinct.angular_provider_operand_selections);
    assert_eq!(replayed.angular_provider_pair_qualifications, distinct.angular_provider_pair_qualifications);

    mixed.last_mut().unwrap().object.name = "DifferentTarget".into();
    assert!(!authority.admits_relation_evidence(&mixed));
}

#[test]
fn issue_192_view_provider_projection_reuses_the_native_pair() {
    use crate::angular_meta::decorators::ClassKind;
    use crate::ir::typescript_resolution::TypeScriptAuthority;
    use crate::work_observations_af_perf_002 as work;

    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    crate::tests::angular_authority_fixture::install(root);
    let source = "import { Component } from '@angular/core'; class Token {} class Target {}
        @Component({ viewProviders: [{ provide: Token, useClass: Target }] }) export class Host {}";
    let file = root.join("main.ts");
    std::fs::write(&file, source).unwrap();
    let authority = TypeScriptAuthority::capture_with_declaration_fields(
        &file,
        source,
        &[root.to_path_buf()],
        None,
        crate::angular_meta::module_metadata::declaration_fields(),
    );
    work::reset();
    let edges = super::project_with_authority(
        file.to_str().unwrap(),
        source,
        "Host",
        ClassKind::Component,
        Some(&authority),
    );
    assert_eq!(edges.len(), 2);
    assert_eq!(edges[0].relation, SemanticRelation::RegistersViewProvider);
    assert_eq!(edges[1].relation, SemanticRelation::ProviderUsesClass);
    assert!(edges.iter().all(|edge| edge.subject.canonical.is_some() && edge.object.canonical.is_some()));
    let counts = work::snapshot();
    assert_eq!(counts.angular_provider_operand_selections, 1);
    assert_eq!(counts.angular_provider_pair_qualifications, 1);
}

#[test]
fn issue_192_written_provider_projection_builds_one_import_index() {
    use crate::angular_meta::decorators::ClassKind;
    use crate::work_observations_af_perf_002 as work;

    let source = "import { Component } from '@angular/core';
        import { TokenA, TokenB, Target } from './providers';
        @Component({ providers: [{ provide: TokenA, useClass: Target },
            { provide: TokenB, useClass: Target }] }) class Host {}";
    work::reset();
    let edges = super::project("main.ts", source, "Host", ClassKind::Component);
    assert_eq!(edges.len(), 4);
    assert_eq!(edges[1].object.name, "Target");
    assert_eq!(edges[3].object.name, "Target");
    assert_eq!(work::snapshot().typescript_value_import_index_builds, 1);
}
