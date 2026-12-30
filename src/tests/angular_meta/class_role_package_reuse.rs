use super::*;
use crate::semantic_intelligence::catalog::builtin_roles;
use crate::semantic_intelligence::typescript::Operation;
use crate::workspace::scope::WorkspaceScope;
use std::{num::NonZeroUsize, sync::Arc};

#[test]
fn issue_192_angular_mixed_owners_share_package_observation() {
    let fixture = tempfile::tempdir().unwrap();
    let root = fixture.path();
    crate::tests::angular_authority_fixture::install(root);
    let enrolled = root.join("enrolled");
    std::fs::create_dir(&enrolled).unwrap();
    let owner = enrolled.join("panel.ts");
    let source = r#"
import { Component } from '@angular/core';
import { Peer, Duplicate } from '../peer';
@Component({ standalone: true, imports: [Peer, Duplicate] })
export class Panel {}
"#;
    std::fs::write(&owner, source).unwrap();
    std::fs::write(
        root.join("peer.ts"),
        r#"
import { Component } from '@angular/core';
@Component({standalone: true}) export class Peer {}
@Component({standalone: true})
@Component({standalone: true})
export class Duplicate {}
"#,
    )
    .unwrap();
    let authority = TypeScriptAuthority::capture_with_demands(
        &owner,
        source,
        &[root.to_owned()],
        None,
        crate::angular_meta::module_metadata::declaration_fields(),
        &[],
    );
    let operation = Operation::open(
        &authority,
        source,
        crate::ir::layers::typescript::SEMANTIC_INPUT_GENERATION,
        None,
    )
    .unwrap();
    let package = builtin_roles(
        "angular",
        "@angular/core",
        "angular:class-role",
        &[("Component", "Component")],
    );
    let plan =
        super::super::Plan::compile([package], NonZeroUsize::MIN, NonZeroUsize::MIN, |claim| {
            Some(claim.to_owned())
        })
        .unwrap();
    let installed = InstalledRolePlan {
        plan: Some(Arc::new(plan)),
        class_enrolled: true,
        member_plan: None,
        member_dependencies: Vec::new(),
        routes: None,
        written_shapes: None,
        scope: WorkspaceScope::new(enrolled.to_str(), &[]).unwrap(),
        dependencies: Vec::new(),
    };
    let facet = |name: &str| {
        authority
            .declaration_facets
            .iter()
            .find(|facet| facet.declaration.name == name)
            .unwrap_or_else(|| panic!("native capture must retain the {name} declaration facet"))
    };
    let panel = facet("Panel");
    let peer = facet("Peer");
    assert!(installed.admits(&panel.declaration));
    assert!(!installed.admits(&peer.declaration));
    let mut roles = RoleEvidence::new(&authority);
    roles.install(installed);
    roles.bind_operation(&operation);
    let (_, peer_kind) = roles.select(peer).unwrap().unwrap();
    assert_eq!(peer_kind, ClassKind::Component);
    assert_eq!(
        roles
            .installed_packages
            .as_ref()
            .unwrap()
            .observation_count(),
        1
    );
    let (panel_decorator, panel_kind) = roles.select(panel).unwrap().unwrap();
    assert_eq!(panel_kind, ClassKind::Component);
    let duplicate = facet("Duplicate");
    assert!(
        !roles
            .installed
            .as_ref()
            .unwrap()
            .admits(&duplicate.declaration)
    );
    assert_eq!(
        roles.declaration(&duplicate.declaration),
        Some(ClassKind::Component)
    );
    assert!(matches!(
        roles.select(duplicate),
        Err(Refusal::CompetingProof)
    ));
    let projection = crate::angular_meta::module_metadata::canonical::project_selected(
        &authority,
        panel,
        panel_decorator,
        panel_kind,
        Some(&mut roles),
        |_| None,
    );
    let [edge] = projection.edges.as_slice() else {
        panic!("only the uniquely qualified peer should produce an import edge");
    };
    assert_eq!(
        edge.relation,
        crate::layers::meta::semantic::SemanticRelation::ImportsModule
    );
    assert_eq!(edge.subject.name, "Panel");
    assert_eq!(edge.object.name, "Peer");
    assert!(edge.subject.canonical.is_some());
    assert!(edge.object.canonical.is_some());
    let mut embedded = RoleEvidence::new(&authority);
    let (embedded_decorator, embedded_kind) = embedded.select(panel).unwrap().unwrap();
    let embedded_projection = crate::angular_meta::module_metadata::canonical::project_selected(
        &authority,
        panel,
        embedded_decorator,
        embedded_kind,
        Some(&mut embedded),
        |_| None,
    );
    let [embedded_edge] = embedded_projection.edges.as_slice() else {
        panic!("the embedded plan should produce the same single import edge");
    };
    assert_eq!(edge.subject.canonical, embedded_edge.subject.canonical);
    assert_eq!(edge.object.canonical, embedded_edge.object.canonical);
    assert_eq!(
        serde_json::to_value(&projection.edges).unwrap(),
        serde_json::to_value(&embedded_projection.edges).unwrap()
    );
    assert_eq!(
        roles
            .installed_packages
            .as_ref()
            .unwrap()
            .observation_count(),
        1
    );
}
