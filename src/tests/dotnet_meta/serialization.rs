// src/tests/dotnet_meta/serialization.rs
//
// Tests for serialization extraction.

#[cfg(feature = "dotnet")]
#[test]
fn issue_192_clr_artifact_recollects_after_declaration_rewrite() {
    use crate::compression::Fidelity;
    use crate::dotnet_meta::semantic::known_csharp_type_identities;
    use crate::ir::compiler::IRCompiler;
    use crate::ir::csharp_resolution::resolve_compilation_units;
    use crate::ir::layers::PatternRecognizer;
    use crate::ir::opcodes::CoreOp;

    struct RenameDeclaration;

    impl PatternRecognizer for RenameDeclaration {
        fn recognize(&self, instructions: &[CoreOp]) -> Vec<CoreOp> {
            instructions.iter().cloned().map(|op| match op {
                CoreOp::DefClass(id, name) if name == "Original" => {
                    CoreOp::DefClass(id, "Rewritten".to_owned())
                }
                other => other,
            }).collect()
        }
    }

    let source = "class Original { public void Run() {} }";
    let mut compiler = IRCompiler::new();
    compiler.add_language_layer(Box::new(crate::ir::layers::csharp::CSharpLayer::new()));
    let mut initial_opcode_visits = 0;
    for rewritten in [false, true] {
        if rewritten {
            compiler.add_pattern_recognizer(Box::new(RenameDeclaration));
        }
        crate::work_observations_af_perf_002::reset();
        let (language, query) = crate::compression::language::language_for_extension("cs").unwrap();
        compiler.compile_focused(
            source, "rewrite", Some("C:/repo/Original.cs"),
            language, query, Fidelity::High, None, None,
        ).unwrap();
        let unit = compiler.csharp_compilation_unit.as_ref().unwrap();
        let classes = resolve_compilation_units(
            std::slice::from_ref(unit), known_csharp_type_identities(),
        );
        let [class] = classes.as_slice() else { panic!("expected one C# declaration") };
        assert_eq!(class.owner, "Original");
        assert_eq!(class.method_ids.iter().map(|(_, ids)| ids.len()).sum::<usize>(), usize::from(!rewritten));
        let observations = crate::work_observations_af_perf_002::snapshot();
        assert_eq!(observations.csharp_compilation_unit_collections, 1 + usize::from(rewritten));
        if rewritten {
            assert_eq!(observations.csharp_compilation_unit_opcode_visits, initial_opcode_visits * 2);
        } else {
            initial_opcode_visits = observations.csharp_compilation_unit_opcode_visits;
            assert!(initial_opcode_visits > 0);
        }
    }
}

#[cfg(feature = "dotnet")]
#[test]
fn issue_192_serialization_compares_exact_class_parts_in_written_order() {
    use crate::compression::Fidelity;
    use crate::dotnet_meta::semantic::{RoleDecisions, known_csharp_type_identities};
    use crate::ir::compiler::IRCompiler;
    use crate::ir::csharp_resolution::{
        CSharpResolution, CSharpTypeIdentityOrigin,
        resolve_compilation_units_for_properties,
    };

    let source = r#"
        using System.Text.Json.Serialization;
        using JsonName = System.Text.Json.Serialization.JsonPropertyNameAttribute;
        using Competing = System.Text.Json.Serialization.JsonPropertyNameAttribute;
        using Competing = Foreign.JsonPropertyNameAttribute;
        class Exact {
            [JsonPropertyName("first"), Competing("unknown")] public int A { get; set; }
            [JsonPropertyName("second")] public int B { get; set; }
            [JsonName("alias")] public int F { get; set; }
            [global::System.Text.Json.Serialization.JsonPropertyName("qualified")] public int G { get; set; }
            [Foreign.OtherAttribute] public int Ignored { get; set; }
            [Label /* method trivia */ ("argument")] public void Before() {}
            struct NestedStruct : IContract { public void Hidden() {} }
            class NestedClass : NestedBase {
                public void Inner() {}
                class Deep : DeepBase {}
            }
            [Label("second")] public void After() {}
        }
        class Conflicted {
            [JsonPropertyName("one"), JsonPropertyName("two")]
            public int C { get; set; }
            [JsonPropertyName("one")] public int AlsoOne { get; set; }
            [DataMember(Name = "unbound")] public int E { get; set; }
            [DataMember] public int LegacyGetter { get; set; }
            [global::System.Runtime.Serialization.DataMember(Name = "bound")] public int H { get; set; }
            [global::System.Runtime.Serialization.DataMember(Name = "a", Name = "b")] public int I { get; set; }
        }
        class Fields {
            [DataMember] public int Field;
            [DataMember(Name = "wire", Empty = "")] public int NamedField;
        }
        class MultipleFields {
            [DataMember] public int Left, Right;
        }
        class RepeatedField {
            [DataMember, DataMember] public int Repeated;
        }
        [Serializable]
        [JsonConverter<WireConverter<Nested>> /* class trivia */ ()]
        class Configured {}
        [JsonConverter(typeof(WireConverter<Nested>))]
        class TypeOfConverter {}
        [JsonConverter(converterType: typeof(WireConverter))]
        class NamedConverter {}
        namespace Foreign {
            class JsonPropertyNameAttribute {}
            class Shadowed {
                [JsonPropertyName("foreign")] public int D { get; set; }
            }
        }
    "#;
    let (language, query) = crate::compression::language::language_for_extension("cs").unwrap();
    let mut compiler = IRCompiler::new();
    compiler.add_language_layer(Box::new(crate::ir::layers::csharp::CSharpLayer::new()));
    crate::work_observations_af_perf_002::reset();
    compiler.compile_focused(
        source, "serialization", Some("C:/repo/Serialization.cs"),
        language, query, Fidelity::High, None, None,
    ).unwrap();
    let unit = compiler.csharp_compilation_unit.as_ref().unwrap();
    let label = compiler.csharp_syntax_facts.attributes.iter()
        .find(|attribute| attribute.written == "Label").unwrap();
    assert_eq!(&source[label.span.start_byte..label.span.end_byte], "Label");
    assert_eq!(
        crate::work_observations_af_perf_002::snapshot().csharp_compilation_unit_collections,
        1
    );
    assert_eq!(
        crate::work_observations_af_perf_002::snapshot().csharp_method_owner_visits,
        4
    );
    assert_eq!(crate::work_observations_af_perf_002::snapshot().csharp_import_collections, 4);
    crate::work_observations_af_perf_002::reset();
    let classes = resolve_compilation_units_for_properties(
        std::slice::from_ref(unit),
        known_csharp_type_identities(),
        |_| super::property_evidence_demand(),
    );
    let roles = RoleDecisions::new(&classes);
    for (owner, expected) in [("Exact", &["Before", "After"][..]), ("NestedClass", &["Inner"][..])] {
        let class = classes.iter().find(|class| class.owner == owner).unwrap();
        assert!(class.methods.iter().map(|method| method.name.as_str()).eq(expected.iter().copied()));
    }
    let exact = classes.iter().find(|class| class.owner == "Exact").unwrap();
    assert_eq!(exact.methods[0].attributes[0].written, "Label");
    assert_ne!(exact.methods[0].attributes[0].span, exact.methods[1].attributes[0].span);
    let declarations: Vec<_> = unit.declaration_parts().collect();
    let outer = declarations.iter().find(|part| part.key.name == "Exact").unwrap();
    let nested = declarations.iter().find(|part| part.key.name == "NestedClass").unwrap();
    let deep = declarations.iter().find(|part| part.key.name == "Deep").unwrap();
    let foreign = declarations.iter().find(|part| part.key.name == "Shadowed").unwrap();
    assert!(outer.base_references.is_empty());
    assert!(outer.key.namespace_path.is_empty());
    assert_eq!(foreign.key.namespace_path, ["Foreign"]);
    assert_eq!(nested.base_references, ["NestedBase"]);
    assert_eq!(nested.key.containing_type_path, ["Exact"]);
    assert_eq!(deep.key.containing_type_path, ["Exact", "NestedClass"]);
    assert_eq!(deep.base_references, ["DeepBase"]);
    let configured = classes.iter().find(|class| class.owner == "Configured").unwrap();
    let part = &configured.raw_parts[0];
    let attributes: Vec<_> = configured.attributes.iter().collect();
    assert!(attributes.iter().all(|attribute| attribute.owner_span == part.span));
    assert_eq!(
        super::observed_class_config(&attributes, source, super::reference()),
        ["Φjson:converter: WireConverter<Nested>", "Φjson:Serializable"]
    );
    for (owner, expected) in [
        ("TypeOfConverter", Some("Φjson:converter: WireConverter<Nested>")),
        ("NamedConverter", None),
    ] {
        let class = classes.iter().find(|class| class.owner == owner).unwrap();
        let attributes: Vec<_> = class.attributes.iter().collect();
        let markers = super::observed_class_config(&attributes, source, super::reference());
        assert!(markers.iter().map(String::as_str).eq(expected));
    }
    let file = &classes[0].raw_parts[0].file;
    let mut results = Vec::new();
    super::compare_property_observations(&roles, source, file, |span, operands_equal, markers_equal, property_markers_equal| {
        results.push((span.start_byte, operands_equal, markers_equal, property_markers_equal));
    });
    results.sort_unstable();
    assert_eq!(results, [
        (source.find("class Exact").unwrap(), true, true, true),
        (source.find("class Conflicted").unwrap(), false, true, false),
        (source.find("class Fields").unwrap(), true, true, true),
        (source.find("class MultipleFields").unwrap(), true, true, false),
        (source.find("class Shadowed").unwrap(), true, true, true),
    ]);
    let repeated = classes.iter().find(|class| class.owner == "RepeatedField").unwrap();
    let field = &repeated.raw_parts[0].written_fields[0];
    assert_eq!(field.members.values().map(String::as_str).collect::<Vec<_>>(), ["Repeated"]);
    assert_eq!(field.attributes.len(), 2);
    assert!(field.attributes.keys().map(|&(start, end)| &source[start..end])
        .eq(["DataMember", "DataMember"]));
    let fields = classes.iter().find(|class| class.owner == "Fields").unwrap();
    let named = &fields.raw_parts[0].written_fields[1];
    let attribute = named.attributes.values().next().unwrap();
    let (start, end) = attribute.member("Name").unwrap().string.unwrap();
    assert_eq!(&source[start..end], "wire");
    let (start, end) = attribute.member("Empty").unwrap().string.unwrap();
    assert_eq!(&source[start - 1..end + 1], "\"\"");
    assert_eq!(start, end);
    for (property_name, expected_origin, expected_name) in [
        ("A", CSharpTypeIdentityOrigin::KnownExternal, "System.Text.Json.Serialization.JsonPropertyNameAttribute"),
        ("B", CSharpTypeIdentityOrigin::KnownExternal, "System.Text.Json.Serialization.JsonPropertyNameAttribute"),
        ("D", CSharpTypeIdentityOrigin::AdmittedSource, "Foreign.JsonPropertyNameAttribute"),
        ("F", CSharpTypeIdentityOrigin::KnownExternal, "System.Text.Json.Serialization.JsonPropertyNameAttribute"),
        ("G", CSharpTypeIdentityOrigin::KnownExternal, "System.Text.Json.Serialization.JsonPropertyNameAttribute"),
    ] {
        let property = classes.iter().flat_map(|class| &class.properties)
            .find(|property| property.name == property_name).unwrap();
        let (_, occurrence, _, _) = property.written_attributes().next().unwrap();
        let Some(CSharpResolution::Resolved { identity, evidence, .. }) =
            property.written_attribute_identity(occurrence)
        else { panic!("expected resolved property attribute for {property_name}") };
        assert_eq!(identity.origin, expected_origin);
        assert_eq!(identity.qualified_name, expected_name);
        assert_eq!(evidence[0].span, occurrence);
        assert_eq!(&evidence[0].file, file);
    }
    let identity = super::reference().property_name.external_type;
    for (name, label) in [
        ("A", None), ("B", Some("second")), ("C", None), ("D", None),
        ("F", Some("alias")), ("G", Some("qualified")),
    ] {
        let property = classes.iter().flat_map(|class| &class.properties)
            .find(|property| property.name == name).unwrap();
        let selected = property.known_attribute_positional_string(identity)
            .and_then(|(start, end)| source.get(start..end));
        assert_eq!(selected, label, "property {name}");
    }
    let unbound = classes.iter().flat_map(|class| &class.properties)
        .find(|property| property.name == "E").unwrap();
    let (_, span, _, _) = unbound.written_attributes().next().unwrap();
    assert!(matches!(
        unbound.written_attribute_identity(span),
        Some(CSharpResolution::Unresolved(_))
    ));
    let member = &super::reference().data_member;
    for (name, label) in [("E", None), ("H", Some("bound")), ("I", None)] {
        let property = classes.iter().flat_map(|class| &class.properties)
            .find(|property| property.name == name).unwrap();
        let selected = property.known_attribute_member_string(member.external_type, member.name_member)
            .and_then(|(start, end)| source.get(start..end));
        assert_eq!(selected, label, "property {name}");
    }
    assert!(!classes.iter().flat_map(|class| &class.properties)
        .any(|property| property.name == "Ignored"));
    assert_eq!(
        crate::work_observations_af_perf_002::snapshot().csharp_property_type_resolutions,
        0
    );
    assert_eq!(
        crate::work_observations_af_perf_002::snapshot().csharp_property_attribute_resolutions,
        8
    );
    assert_eq!(
        crate::work_observations_af_perf_002::snapshot().csharp_declaration_attribute_resolutions,
        5
    );
}

#[cfg(test)]
#[allow(clippy::module_inception)]
mod tests {
    use crate::compression::Fidelity;
    use crate::dotnet_meta::serialization::extract_serialization;

    #[test]
    fn test_extracts_json_properties() {
        let source = r#"
            public class User {
                [JsonPropertyName("user_id")]
                public int Id { get; set; }
                
                [JsonPropertyName("full_name")]
                public string Name { get; set; }
            }
        "#;
        let result = extract_serialization(source, Fidelity::Medium);
        assert!(result.is_some());
        let block = result.unwrap();
        assert!(block.lines.iter().any(|l| l.contains("Φprop:user_id")));
        assert!(block.lines.iter().any(|l| l.contains("Φprop:full_name")));
    }

    #[test]
    fn written_serialization_preserves_family_order_and_marker_limit() {
        let source = r#"
            [Serializable]
            public class Record {
                [DataMember] public int Last;
                [JsonPropertyName("first")] public int First;
                [JsonPropertyName("first")] public int Adjacent;
                [JsonPropertyName("second")] public int Second;
                [JsonPropertyName("first")] public int Repeated;
                [JsonPropertyName("four")] public int Four;
                [JsonPropertyName("five")] public int Five;
                [JsonPropertyName("six")] public int Six;
                [JsonPropertyName("seven")] public int Seven;
                [JsonPropertyName("eight")] public int Eight;
                [JsonPropertyName("nine")] public int Nine;
                [JsonPropertyName("ten")] public int Ten;
            }
        "#;
        let block = extract_serialization(source, Fidelity::Medium).unwrap();
        assert_eq!(block.lines, [
            "Φjson:Serializable", "Φprop:first", "Φprop:second", "Φprop:first",
            "Φprop:four", "Φprop:five", "Φprop:six", "Φprop:seven", "Φprop:eight",
            "Φprop:nine", "Φprop:ten",
        ]);
        assert!(extract_serialization(source, Fidelity::Low).is_none());
    }

    #[test]
    fn test_returns_none_for_no_serialization() {
        let source = r#"
            public class Person {
                public string Name { get; set; }
            }
        "#;
        let result = extract_serialization(source, Fidelity::Medium);
        assert!(result.is_none());
    }
}
