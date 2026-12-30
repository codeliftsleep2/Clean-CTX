use crate::angular_meta::formly::{FormlyKind, expand_phi, extract_formly_shape, has_formly};
use crate::angular_meta::run_meta_layer_with_config;
use crate::compression::Fidelity;
use crate::config::MetaLayerConfig;

#[test]
fn formly_forms_extraction_does_not_use_legacy_prefix_membership_scans() {
    let source = imported("[{ key: 'name', type: 'input' }]");
    crate::meta_util::reset_legacy_membership_call_count();

    let shape = extract_formly_shape(&source, Fidelity::High).expect("Formly shape");

    assert!(!shape.is_empty());
    assert_eq!(
        crate::meta_util::legacy_membership_call_count(),
        0,
        "Formly extraction must query a reusable lexical index"
    );
}

fn render(source: &str, fidelity: Fidelity) -> String {
    extract_formly_shape(source, fidelity)
        .map(|shape| shape.render(fidelity))
        .unwrap_or_default()
}

fn imported(fields: &str) -> String {
    format!(
        "import {{ FormlyFieldConfig }} from '@ngx-formly/core';\n\
         fields: FormlyFieldConfig[] = {fields};"
    )
}

#[test]
fn red_fm1_detection_via_ngx_formly_import() {
    let source = imported("[{ key: 'name', type: 'input' }]");
    assert!(has_formly(&source));
    assert!(render(&source, Fidelity::Medium).contains("Φffield:name type=input"));
}

#[test]
fn red_fm2_type_usage_detects_without_import() {
    let source = "fields: FormlyFieldConfig[] = [{ key: 'name', type: 'input' }];";
    assert!(has_formly(source));
}

#[test]
fn red_fm3_ordinary_key_type_objects_do_not_activate() {
    let source = "const fields = [{ key: 'name', type: 'input' }];";
    assert!(!has_formly(source));
    assert!(render(source, Fidelity::High).is_empty());
}

#[test]
fn ambiguous_formly_properties_do_not_publish_guessed_metadata() {
    let source = imported(
        "[{key:'first', key:'second', type:'input'}, {key:'stable', type:'input', type:'select'}, {key:'spread', ...options}, {key:'computed', [property]: 'value'}]",
    );
    let output = render(&source, Fidelity::High);
    assert!(output.contains("Φffield:stable"), "{output}");
    for withheld in ["first", "second", "type=", "spread", "computed"] {
        assert!(!output.contains(withheld), "{output}");
    }
}

#[test]
fn issue_192_formly_native_and_written_fields_share_independent_selection() {
    let fields = r#"[
        { key: 'discarded', key },
        { key: 'stable', type: 'input', type, expressionProperties: {'props.required': true},
          hideExpression: false, fieldGroup: [{ key: 'child', type: 'select' }] },
        { key: 'ambiguous-group', fieldGroup: [{key: 'removed'}], fieldGroup },
        { key: 'ambiguous-expression', hideExpression: false, hideExpression,
          expressionProperties: {'props.disabled': true} },
        { key: 'dynamic-targets', hideExpression: false,
          expressionProperties: {'props.disabled': true, ...externalExpressions} }
    ]"#;
    let native = format!(
        "import {{ FormlyFieldConfig }} from '@ngx-formly/core'; const fields: FormlyFieldConfig[] = {fields};"
    );
    let written = imported(fields);
    let expected = render(&native, Fidelity::High);
    assert!(expected.contains("Φffield:stable"));
    assert!(expected.contains("Φfgroup:stable fields=[child]"));
    let expression = expected.find("Φfexpr:stable → props.required").unwrap();
    let presence = expected.find("Φfexpr:stable → hideExpression").unwrap();
    assert!(expression < presence, "{expected}");
    assert!(expected.contains("Φfexpr:ambiguous-expression → props.disabled"));
    assert!(expected.contains("Φfexpr:dynamic-targets → hideExpression"));
    assert!(!expected.contains("Φfexpr:dynamic-targets → props.disabled"));
    for withheld in [
        "discarded",
        "type=input",
        "removed",
        "ambiguous-expression → hideExpression",
    ] {
        assert!(!expected.contains(withheld), "{expected}");
    }
    assert_eq!(render(&written, Fidelity::High), expected);
}

#[test]
fn valid_formly_arrays_require_the_exact_written_type() {
    let source = r#"
import type { FormlyFieldConfig as Field, FormlyFieldConfig as ShadowField } from '@ngx-formly/core';
import { FormlyFieldConfig } from './foreign';
import type { FormlyFieldConfig as Ambiguous } from '@ngx-formly/core';
import type { OtherConfig as Ambiguous } from './foreign';
const typed: Field[] = [{key:'typed'}];
const structural = [{key:'satisfied'}] satisfies Field[];
const generic: ReadonlyArray<Field> = [{key:'generic'}];
const parameterized: Field<string>[] = [{key:'parameterized'}];
const fields: FormlyFieldConfig[] = [{key:'foreign'}];
const ambiguous: Ambiguous[] = [{key:'competing'}];
function scoped() {
  type ShadowField = { key: string };
  const nested: ShadowField[] = [{key:'shadowed'}];
}
"#;
    crate::work_observations_af_perf_002::reset();
    let output = render(source, Fidelity::High);
    assert_eq!(crate::work_observations_af_perf_002::snapshot().typescript_written_type_import_index_builds, 1);
    for included in ["typed", "satisfied", "generic", "parameterized"] {
        assert!(output.contains(&format!("Φffield:{included}")), "{output}");
    }
    assert!(
        !output.contains("foreign") && !output.contains("shadowed") && !output.contains("competing"),
        "{output}"
    );
}

#[test]
fn red_fm4_low_counts_top_level_fields_only() {
    let source = imported(
        "[{ key: 'a', type: 'input' }, { key: 'b', type: 'select' }, \
         { key: 'c', type: 'checkbox' }]",
    );
    let output = render(&source, Fidelity::Low);
    assert_eq!(output, "// --- Φ Formly Meta ---\nΦffield:count=3\n");
    assert!(!output.contains("Φffield:a"));
}

#[test]
fn red_fm5_medium_emits_top_level_fields_only() {
    let source = imported(
        "[{ key: 'a', type: 'input' }, { key: 'b', type: 'select' }, \
         { key: 'c', type: 'checkbox' }]",
    );
    let output = render(&source, Fidelity::Medium);
    assert!(output.contains("Φffield:a type=input"));
    assert!(output.contains("Φffield:b type=select"));
    assert!(output.contains("Φffield:c type=checkbox"));
    assert!(!output.contains("Φfgroup:"));
    assert!(!output.contains("Φfexpr:"));
}

#[test]
fn red_fm6_multiline_formatting_is_equivalent() {
    let compact = imported("[{key:'a',type:'input'},{key:\"b\",type:`select`}]");
    let formatted = imported(
        "[\n  {\n    key: 'a',\n    type: 'input',\n  },\n  {\n    key: \"b\",\n    type: `select`,\n  },\n]",
    );
    assert_eq!(
        render(&compact, Fidelity::High),
        render(&formatted, Fidelity::High)
    );
}

#[test]
fn red_fm7_field_group_preserves_child_order() {
    let source = imported(
        "[{ key: 'address', fieldGroup: [\
         { key: 'street', type: 'input' }, { key: 'city', type: 'input' }\
         ] }]",
    );
    assert!(render(&source, Fidelity::High).contains("Φfgroup:address fields=[street,city]"));
}

#[test]
fn red_fm8_nested_groups_preserve_hierarchy() {
    let source = imported(
        "[{ key: 'profile', fieldGroup: [{ key: 'address', fieldGroup: [\
         { key: 'street', type: 'input' }] }] }]",
    );
    let output = render(&source, Fidelity::High);
    let profile = output
        .find("Φfgroup:profile fields=[address]")
        .expect("profile group");
    let address = output
        .find("Φfgroup:address fields=[street]")
        .expect("address group");
    assert!(profile < address);
}

#[test]
fn red_fm9_hide_expression_is_structural_only() {
    let source = imported("[{ key: 'state', hideExpression: model => !model.country }]");
    let output = render(&source, Fidelity::High);
    assert!(output.contains("Φfexpr:state → hideExpression"));
    assert!(!output.contains("!model.country"));
}

#[test]
fn red_fm10_expression_properties_emit_only_controlled_property() {
    let source = imported(
        "[{ key: 'details', expressionProperties: {\
         'props.disabled': model => !model.enabled,\
         'props.label': model => model.secret } }]",
    );
    let output = render(&source, Fidelity::High);
    assert!(output.contains("Φfexpr:details → props.disabled"));
    assert!(!output.contains("model.enabled"));
    assert!(!output.contains("props.label"));
}

#[test]
fn red_fm11_dynamic_key_and_type_are_not_fabricated() {
    let source = imported("[{ key: getKey(), type: 'input' }, { key: 'stable', type: fieldType }]");
    let output = render(&source, Fidelity::Medium);
    assert!(!output.contains("getKey"));
    assert!(!output.contains("fieldType"));
    assert!(output.contains("Φffield:stable"));
    assert!(!output.contains("Φffield:stable type="));
}

#[test]
fn red_fm12_template_copy_is_excluded() {
    let source = imported(
        "[{ key: 'name', type: 'input', props: { label: 'Customer Name',\
         placeholder: 'Enter your full legal name' } }]",
    );
    let output = render(&source, Fidelity::High);
    assert!(!output.contains("Customer Name"));
    assert!(!output.contains("Enter your full legal name"));
}

#[test]
fn red_fm13_fidelity_gating_is_exact() {
    let source = imported(
        "[{ key: 'address', fieldGroup: [{ key: 'state', type: 'select',\
         hideExpression: model => !model.country }] }]",
    );
    let low = render(&source, Fidelity::Low);
    let medium = render(&source, Fidelity::Medium);
    let high = render(&source, Fidelity::High);
    assert!(low.contains("Φffield:count=1"));
    assert!(!low.contains("Φfgroup:") && !low.contains("Φfexpr:"));
    assert!(medium.contains("Φffield:address"));
    assert!(!medium.contains("Φfgroup:") && !medium.contains("Φfexpr:"));
    assert!(high.contains("Φfgroup:address fields=[state]"));
    assert!(high.contains("Φfexpr:state → hideExpression"));
}

#[test]
fn red_fm14_configuration_opt_out_is_isolated() {
    let source = r#"
import { FormlyFieldConfig } from '@ngx-formly/core';
import { signal } from '@angular/core';
const fields: FormlyFieldConfig[] = [{ key: 'name', type: 'input' }];
const signalValue = signal(0);
"#;
    let mut config = MetaLayerConfig::default();
    config.formly.enabled = false;
    let output = run_meta_layer_with_config(source, &[], Fidelity::High, Some(&config))
        .expect("signals remain enabled")
        .render();
    assert!(!output.contains("Formly Meta"));
    assert!(!output.contains("Φffield:"));
    assert!(output.contains("Φsignal:signalValue"));
}

#[test]
fn red_fm15_reactive_forms_and_formly_coexist() {
    let source = imported("[{ key: 'name', type: 'input' }]")
        + "\nimport { FormGroup, FormControl } from '@angular/forms';\
           form = new FormGroup({ name: new FormControl('') });";
    let output = run_meta_layer_with_config(source.as_str(), &[], Fidelity::High, None)
        .expect("both layers should activate")
        .render();
    assert!(output.contains("// --- Φ Forms Meta ---"));
    assert!(output.contains("Φcontrol:name"));
    assert!(output.contains("// --- Φ Formly Meta ---"));
    assert!(output.contains("Φffield:name type=input"));
    assert_eq!(output.matches("Φffield:name").count(), 1);
}

#[test]
fn plain_fields_assignment_is_supported_only_with_import_gate() {
    let source = "import { FormlyModule } from '@ngx-formly/core';\n\
                  this.fields = [{ key: 'name', type: 'input' }];";
    assert!(render(source, Fidelity::Medium).contains("Φffield:name type=input"));
}

#[test]
fn marker_vocabulary_implements_shared_phi_contract() {
    use crate::angular_meta::phi::PhiMarker;
    assert_eq!(FormlyKind::Field.marker_prefix(), "Φffield:");
    assert_eq!(expand_phi("Φfgroup"), Some("Formly field group"));
}

#[test]
fn production_dispatch_reaches_formly_only_source() {
    use crate::layers::meta::{AngularMetaLayer, MetaLayer};
    use std::path::Path;

    let source = imported("[{ key: 'name', type: 'input' }]");
    let layer = AngularMetaLayer::new();
    assert!(layer.is_applicable(&source, Path::new("fields.ts"), None));
    let output = layer
        .enrich_with_path(&source, Path::new("fields.ts"), &[], Fidelity::Medium, None)
        .expect("Formly-only source must reach production enrichment");
    assert!(output.rendered.contains("// --- Φ Formly Meta ---"));
}

#[cfg(feature = "angular")]
#[test]
fn issue_192_forms_applicability_and_rendering_share_native_capture() {
    use crate::{
        layers::{LayerRegistry, meta::MetaLayerContext},
        meta_util::LexicalRegions,
    };
    use std::path::Path;
    let formly = "import { FormlyFieldConfig } from '@ngx-formly/core'; const fields: FormlyFieldConfig[] = [{ key: 'name', type: 'input' }];";
    let combined = format!(
        "{formly}\nimport {{ FormGroup, FormControl }} from '@angular/forms'; const form = new FormGroup({{ name: new FormControl('') }});"
    );
    let registry = LayerRegistry::default();
    let evaluate = |source: &str, upstream: Option<&tree_sitter::Tree>| {
        let regions = LexicalRegions::new(source);
        let mut context = MetaLayerContext::new(
            source,
            Path::new("fields.ts"),
            &[],
            &[],
            Fidelity::High,
            None,
            &regions,
        );
        context.typescript_tree = upstream;
        crate::work_observations_af_perf_002::reset();
        let (outputs, _, _) = registry.evaluate_meta_layers_context(&context);
        let rendered = outputs
            .into_iter()
            .map(|output| output.rendered)
            .collect::<Vec<_>>()
            .join("\n");
        (rendered, crate::work_observations_af_perf_002::snapshot())
    };
    let (rendered, counts) = evaluate(formly, None);
    assert!(rendered.contains("Φffield:name type=input"));
    assert_eq!(
        (
            counts.form_shape_parses,
            counts.reactive_form_evaluations,
            counts.formly_evaluations
        ),
        (1, 0, 1)
    );
    let (rendered, counts) = evaluate(&combined, None);
    assert!(rendered.contains("Φcontrol:name"));
    assert!(rendered.contains("Φffield:name type=input"));
    assert_eq!(
        (
            counts.form_shape_parses,
            counts.reactive_form_evaluations,
            counts.formly_evaluations
        ),
        (1, 1, 1)
    );
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&crate::compression::language::safe_typescript_language().unwrap())
        .unwrap();
    let upstream = parser.parse(&combined, None).unwrap();
    let (with_capture, counts) = evaluate(&combined, Some(&upstream));
    assert_eq!(with_capture, rendered);
    assert_eq!(
        (
            counts.form_shape_parses,
            counts.reactive_form_evaluations,
            counts.formly_evaluations
        ),
        (0, 1, 1)
    );
    let (_, counts) = evaluate("const unrelated = 1;", None);
    assert_eq!(
        (
            counts.form_shape_parses,
            counts.reactive_form_evaluations,
            counts.formly_evaluations
        ),
        (0, 0, 0)
    );
    let formly_with_unused_forms_import = format!(
        "{formly}\nimport {{FormGroup}} from '@angular/forms';"
    );
    let layer = registry.meta_layers().iter().find(|layer| layer.name() == "angular").unwrap();
    crate::work_observations_af_perf_002::reset();
    assert!(layer.is_applicable(&formly_with_unused_forms_import, Path::new("fields.ts"), None));
    let counts = crate::work_observations_af_perf_002::snapshot();
    assert_eq!((counts.form_shape_parses, counts.reactive_form_evaluations, counts.formly_evaluations), (1, 1, 1));
}
#[test]
fn issue_192_formly_profile_selects_nested_fields_on_the_same_syntax() {
    use super::{extract_with_profile, profile};
    let source = "import '@ngx-formly/core';\nconst revisedFields = [{key: 'parent', fieldGroup: [{key: 'child', replacement: 'email'}]}];";
    let revised_definition = include_str!("../../angular_meta/formly-reference.json")
        .replace("\"name\":\"type\"", "\"name\":\"replacement\"")
        .replace("\"name\":\"fields\"", "\"name\":\"revisedFields\"");
    let revised = profile::Profile::compile(&revised_definition).unwrap();
    drop(revised_definition);
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&crate::compression::language::safe_typescript_language().unwrap()).unwrap();
    let tree = parser.parse(source, None).unwrap();
    let regions = crate::meta_util::LexicalRegions::new(source);
    for root in [Some(tree.root_node()), None] {
        assert!(extract_with_profile(source, &regions, true, root, profile::profile()).is_none());
        let shape = extract_with_profile(source, &regions, true, root, &revised).unwrap();
        assert_eq!(shape.fields[0].children[0].field_type.as_deref(), Some("email"));
    }
}

#[test]
fn issue_192_formly_does_not_project_prefixes_of_dynamic_operands() {
    let source = "import '@ngx-formly/core';\nconst fields = [{key: 'parent', type: 'text', fieldGroup: [{key: 'child'}].concat(other), expressions: {hide: hidden} || other}];";
    let regions = crate::meta_util::LexicalRegions::new(source);
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&crate::compression::language::safe_typescript_language().unwrap())
        .unwrap();
    let tree = parser.parse(source, None).unwrap();
    for root in [Some(tree.root_node()), None] {
        let shape = super::extract_with_profile(source, &regions, true, root, super::profile::profile()).unwrap();
        let field = &shape.fields[0];
        assert_eq!(field.key.as_deref(), Some("parent"));
        assert_eq!(field.field_type.as_deref(), Some("text"));
        assert!(field.children.is_empty());
        assert!(field.expressions.is_empty());
    }
}
