//! Phase 4 RED compatibility contract for Angular Template semantics.

use super::*;

const ANGULAR_TEMPLATE_SOURCE: &str = r#"
import { Component } from '@angular/core';
@Component({ selector: 'x-host', templateUrl: './host.html' })
export class HostComponent {}
"#;

#[test]
fn issue_192_form_marker_revision_preserves_semantic_compatibility() {
    let cases = [
        ("form.component.ts", 15, r#"
import { Component } from '@angular/core';
import { FormControl, Validators } from '@angular/forms';
@Component({ selector: 'x-form', template: '' })
export class FormComponent {
    control = new FormControl(...options, Validators.required);
}
"#),
        ("formly.component.ts", 16, r#"
import { Component } from '@angular/core';
import { FormlyFieldConfig } from '@ngx-formly/core';
@Component({ selector: 'x-fields', template: '' })
export class FieldsComponent {
    fields: FormlyFieldConfig[] = [{key: 'field', expressionProperties: {...unavailable}}];
}
"#),
    ];
    let config = crate::tests::test_config();
    let current = GenerationCatalog::current();
    for (path, prior_generation, source) in cases {
        let previous = GenerationCatalog::current().with_generation(ProducerKey::AngularMarkers, prior_generation);
        let path = Path::new(path);
        let current = derive_with_catalog(source, path, &config, &current).unwrap();
        let previous = derive_with_catalog(source, path, &config, &previous).unwrap();
        assert!(current.canonical_producers.differs_bidirectionally(&previous.canonical_producers));
        assert_eq!(current.semantic_producers, previous.semantic_producers);
        assert_eq!(current.canonical_config, previous.canonical_config);
    }
}

#[test]
fn issue_192_provider_position_revision_preserves_marker_compatibility() {
    let source = "import { NgModule } from '@angular/core'; @NgModule(wrap({ providers: [] })) class Module {}";
    let path = Path::new("module.ts");
    let config = crate::tests::test_config();
    let current = GenerationCatalog::current();
    let prior = current.clone().with_generation(ProducerKey::AngularSemantic, 99);
    let current = derive_with_catalog(source, path, &config, &current).unwrap();
    let prior = derive_with_catalog(source, path, &config, &prior).unwrap();
    assert!(current.semantic_producers.differs_bidirectionally(&prior.semantic_producers));
    assert_eq!(current.canonical_producers, prior.canonical_producers);
}

#[test]
fn angular_template_semantics_increment_only_the_existing_angular_producer() {
    assert_eq!(
        crate::layers::meta::ANGULAR_SEMANTIC_PRODUCER_GENERATION,
        100,
        "qualified provider metadata advances the existing Angular/NgRx producer cohort"
    );
    assert_eq!(
        crate::layers::meta::ANGULAR_MARKER_PRODUCER_GENERATION,
        17,
        "qualified form operands advance the existing Angular/NgRx marker cohort"
    );

    let config = crate::tests::test_config();
    let current = derive_with_catalog(
        ANGULAR_TEMPLATE_SOURCE,
        Path::new("host.component.ts"),
        &config,
        &GenerationCatalog::current(),
    )
    .expect("current Angular identity");
    let prior = derive_with_catalog(
        ANGULAR_TEMPLATE_SOURCE,
        Path::new("host.component.ts"),
        &config,
        &GenerationCatalog::current().with_generation(ProducerKey::AngularSemantic, 1),
    )
    .expect("prior Angular identity");

    assert!(
        current
            .semantic_producers
            .differs_bidirectionally(&prior.semantic_producers),
        "generation 1 snapshots must be incompatible with Phase 4 Angular semantics"
    );
    assert_eq!(
        current.canonical_producers, prior.canonical_producers,
        "HasTemplate must not change canonical or marker producer identity"
    );
}
