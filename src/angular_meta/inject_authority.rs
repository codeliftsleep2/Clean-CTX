//! Class-field inject dependencies from retained value endpoints, not spellings.
#[cfg(feature = "angular")]
use super::{
    class_role_authority as roles, decorators::ClassKind, inject_evidence::ClassInitializerEvidence,
};
#[cfg(feature = "angular")]
use crate::ir::invocation_evidence::{
    ArgumentQualifier, InvocationEvidenceView,
};
use crate::ir::typescript_resolution::DeclarationId;
#[cfg(feature = "angular")]
use crate::ir::typescript_resolution::TypeScriptAuthority;
use crate::layers::meta::canonical_endpoint::CanonicalEndpoint;
use crate::layers::meta::semantic::{EntityRef, SemanticEdge, SemanticRelation};

#[cfg(all(feature = "angular", test))]
pub(crate) fn project(
    source: &str,
    authority: &TypeScriptAuthority,
    classes: &[ClassInitializerEvidence],
    invocations: &InvocationEvidenceView<'_>,
) -> Vec<SemanticEdge> {
    project_with_roles(
        authority,
        classes,
        invocations,
        &mut roles::RoleDecisions::new(source, authority),
    )
}

#[cfg(feature = "angular")]
pub(crate) fn project_with_roles(
    authority: &TypeScriptAuthority,
    classes: &[ClassInitializerEvidence],
    invocations: &InvocationEvidenceView<'_>,
    decisions: &mut roles::RoleDecisions<'_, '_>,
) -> Vec<SemanticEdge> {
    let mut edges = Vec::new();
    for class in classes {
        let Some(start) = class
            .class_span
            .end_byte()
            .checked_sub(class.raw_class.len())
        else {
            continue;
        };
        let Some(role) = decisions.role(start, &class.raw_class) else {
            continue;
        };
        let owner_type = match role.kind {
            ClassKind::Component => "Component",
            ClassKind::Service => "Service",
            ClassKind::Directive => "Directive",
            _ => continue,
        };
        let owner = &role.declaration;
        if owner.name != class.consumer {
            continue;
        }
        for field in &class.fields {
            if field.receiver.is_empty()
                || field.optional_call
                || field.field_span.start_byte() < class.class_span.start_byte()
                || field.field_span.end_byte() > class.class_span.end_byte()
                || field.initializer_span.start_byte() < field.field_span.start_byte()
                || field.initializer_span.end_byte() > field.field_span.end_byte()
                || field.invocation_span != Some(field.initializer_span)
            {
                continue;
            }
            let Some(call) = invocations.unique_occurrence_at_span(field.initializer_span) else {
                continue;
            };
            let Some(callee_span) = call.callee().reference_span() else {
                continue;
            };
            // Resolve the entire qualification. A member named inject on an
            // unrelated receiver cannot borrow the Angular export's role.
            let Some(api) = authority.value_reference_at(callee_span) else {
                continue;
            };
            let inject = super::inject_reference::identity();
            if !roles::public_api(authority, api, inject.module, inject.name) {
                continue;
            }
            let Some(argument) = call.arguments().first() else {
                continue;
            };
            if argument.qualifier() != &ArgumentQualifier::Plain
                || invocations.slice(argument.span()).is_err()
            {
                continue;
            }
            let Some(token) = authority.value_reference_at(argument.span()) else {
                if let Some(name) = authority.unbound_value_at(argument.span()) {
                    // Preserve the established symbolic relationship, without
                    // inventing a declaration endpoint or canonical annotation.
                    edges.push(SemanticEdge {
                        relation: SemanticRelation::Injects,
                        subject: EntityRef::new("angular", owner_type, &owner.name)
                            .with_file(owner.source.to_string_lossy().into_owned()),
                        object: EntityRef::new("angular", "Service", name),
                        layer: "angular",
                        call_evidence: None,
                    });
                }
                continue;
            };
            edges.push(canonical_edge(owner, owner_type, token));
        }
    }
    edges
}

/// Constructor and field syntax share the same owner/token dependency fact.
pub(super) fn canonical_edge(
    owner: &DeclarationId,
    owner_type: &'static str,
    token: &DeclarationId,
) -> SemanticEdge {
    let mut subject = EntityRef::new("angular", owner_type, &owner.name)
        .with_file(owner.source.to_string_lossy().into_owned());
    // Injects is the existing owner-to-token dependency fact, not a call
    // census. Multiple fields using the same token retain one fact.
    subject.canonical = Some(CanonicalEndpoint::Declaration {
        declaration: owner.into(),
        site: Some((owner.start, owner.end)),
    });
    let mut object = EntityRef::new("angular", "Service", &token.name)
        .with_file(token.source.to_string_lossy().into_owned());
    object.canonical = Some(CanonicalEndpoint::Declaration {
        declaration: token.into(),
        site: None,
    });
    SemanticEdge {
        relation: SemanticRelation::Injects,
        subject,
        object,
        layer: "angular",
        call_evidence: None,
    }
}
