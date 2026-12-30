use super::compile;
use crate::work_observations_af_perf_002 as work;

#[test]
fn issue_192_clr_production_compilation_combines_independent_property_demands() {
    let source = r#"
using Microsoft.EntityFrameworkCore;
using System.Text.Json.Serialization;
class Entity {}
class Context : DbContext {
    [JsonPropertyName("entities")]
    public DbSet<Entity> Entities { get; set; }
    [JsonPropertyName("label")]
    public UnavailableMetadataType Label { get; set; }
    public Other<Missing> Irrelevant { get; set; }
}
"#;

    work::reset();
    let ordinary = compile(source);
    let counts = work::snapshot();
    assert_eq!(counts.csharp_property_type_resolutions, 0);
    assert_eq!(counts.csharp_property_attribute_resolutions, 0);

    let subscriber = tracing_subscriber::fmt()
        .with_env_filter("clean_ctx::semantic_ef=trace,clean_ctx::semantic_serialization=trace")
        .with_writer(std::io::sink)
        .finish();
    work::reset();
    let observed = tracing::subscriber::with_default(subscriber, || compile(source));
    let counts = work::snapshot();
    assert_eq!(counts.csharp_property_type_resolutions, 2);
    assert_eq!(counts.csharp_property_attribute_resolutions, 1);
    assert_eq!(counts.csharp_property_rule_evaluations, 1);
    assert_eq!(counts.csharp_property_parity_unbound, 0);
    assert_eq!(
        serde_json::to_value(&observed.semantic_edges).unwrap(),
        serde_json::to_value(&ordinary.semantic_edges).unwrap(),
    );
}

#[test]
fn issue_192_clr_property_dependencies_include_only_requested_type_operands() {
    use crate::ir::csharp_resolution::{
        CSharpTypeIdentity, PropertyDemand, dependency_obligations,
        resolve_units_and_owner_obligations,
    };

    let compilation = compile(r#"
using Microsoft.EntityFrameworkCore;
using System.Text.Json.Serialization;
class Entity {}
class Context : DbContext {
    [JsonPropertyName("entities")]
    public DbSet<Entity> Entities { get; set; }
    [JsonPropertyName("label")]
    public UnavailableMetadataType Label { get; set; }
}
"#);
    let unit = compilation.csharp_compilation_unit.unwrap();
    let owner = unit.declaration_parts().next().unwrap().file.clone();
    let units = [unit];
    let attributes = [CSharpTypeIdentity::known_external(
        "System.Text.Json.Serialization.JsonPropertyNameAttribute",
    )];
    let demand = crate::dotnet_meta::semantic::embedded_property_demand()
        .with_attribute_demand(PropertyDemand::WrittenAttributes {
            names: &["JsonPropertyName"], external: &attributes,
        });
    let external = crate::dotnet_meta::semantic::known_csharp_type_identities();
    let resolved = resolve_units_and_owner_obligations(&units, &owner, external, |_| demand);
    let (_, discovered) = dependency_obligations(&units, &owner, external, demand);
    let context = resolved.classes.iter().find(|class| class.owner == "Context").unwrap();
    assert!(context.properties.iter().any(|property| property.name == "Label"));
    let properties = resolved.property_dependencies;
    assert_eq!(properties.requirements.len(), 2);
    assert_eq!(discovered.requirements.len(), 2);
    assert_eq!(properties.discovery_terms, discovered.discovery_terms);
    assert!(properties.discovery_terms.contains("Entity"));
    assert!(!properties.discovery_terms.contains("UnavailableMetadataType"));
    assert!(properties.reasons.is_empty());
}

#[test]
fn issue_192_clr_written_bases_reuse_class_owned_compilation_inputs() {
    let source = r#"
class Outer : Root, IFirst, ISecond {
    struct Nested : IForeign {}
    class Inner : InnerRoot {}
}

#[test]
fn issue_192_clr_direct_base_observation_preserves_operand_and_owner() {
    use crate::ir::csharp_resolution::{
        CSharpResolution, CSharpTypeIdentity, DirectBaseObservation, PropertyDemand,
        resolve_compilation_class_ancestry,
    };

    let source = "class Root {} class Derived : Root, System.IDisposable {} \
                  class Duplicate : Root {} class Duplicate : Root {}";
    let unit = compile(source).csharp_compilation_unit.unwrap();
    let external = [CSharpTypeIdentity::known_external("System.IDisposable")];
    let mut operands = Vec::new();
    resolve_compilation_class_ancestry(
        &unit,
        &external,
        PropertyDemand::None,
        Some(|observation: DirectBaseObservation<'_>| {
            assert_eq!(observation.owner.key.name, "Derived");
            let CSharpResolution::Resolved { evidence, .. } = observation.resolution else {
                panic!("expected a resolved direct base operand");
            };
            assert_eq!(evidence[0].file, observation.owner.file);
            assert_eq!(evidence[0].span, observation.occurrence);
            let span = observation.occurrence;
            operands.push(source[span.start_byte..span.end_byte].trim());
        }),
    );
    assert_eq!(operands, ["Root", "System.IDisposable"]);
}

#[test]
fn issue_192_clr_source_interface_competes_with_external_identity_at_exact_arity() {
    use crate::ir::csharp_resolution::{
        CSharpResolution, CSharpTypeIdentity, resolve_explicit_type_reference,
    };
    use crate::ir::csharp_symbols::CSharpSourceSymbolIndex;

    let unit = compile("namespace Vendor; interface IContract<T> {}")
        .csharp_compilation_unit.unwrap();
    let index = CSharpSourceSymbolIndex::build(unit.declaration_parts().cloned());
    let external = [
        CSharpTypeIdentity::known_external("Vendor.IContract"),
        CSharpTypeIdentity::known_external_with_arity("Vendor.IContract", 1),
    ];
    assert!(matches!(resolve_explicit_type_reference("Vendor.IContract<int>", &external, &index),
        CSharpResolution::Ambiguous(_)));
    assert!(matches!(resolve_explicit_type_reference("Vendor.IContract", &external, &index),
        CSharpResolution::Resolved { identity, .. } if identity == external[0]));
}
class NoBase {
    record Nested : IForeign;
}
struct Container {
    class Contained : ContainerRoot {}
}
"#;
    let compilation = compile(source);
    let unit = compilation.csharp_compilation_unit.unwrap();
    let bases = unit.written_class_bases().collect::<Vec<_>>();
    assert_eq!(bases, [("Outer", "Root"), ("Inner", "InnerRoot"), ("Contained", "ContainerRoot")]);
    let contained = unit.declaration_parts().find(|part| part.key.name == "Contained").unwrap();
    assert_eq!(contained.key.containing_type_path, ["Container"]);
    let (_, outer) = unit.written_class_base_operands().find(|(owner, _)| *owner == "Outer").unwrap();
    assert!(outer.iter().map(|(span, name)| {
        assert_eq!(source[span.start_byte..span.end_byte].trim(), name);
        name.as_str()
    }).eq(["Root", "IFirst", "ISecond"]));
}
