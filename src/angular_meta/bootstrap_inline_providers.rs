//! Declared inline membership on a proved bootstrap invocation; no effective providers.
use crate::ir::typescript_resolution::TypeScriptAuthority;
use crate::ir::typescript_resolution::declaration_facets::{
    ExpressionFacet, ExpressionValue, InvocationFacet,
};
use crate::layers::meta::semantic::{EntityRef, SemanticEdge};

pub(super) fn project_call(
    authority: &TypeScriptAuthority,
    call: &InvocationFacet,
    args: &[ExpressionFacet],
    subject: EntityRef,
) -> Vec<SemanticEdge> {
    let Some(value) = registration_root(authority, call, args) else {
        return Vec::new();
    };
    super::provider_imported::project_entries_at(
        authority,
        (&call.source, &call.source_hash),
        subject,
        value,
        false,
        super::provider_position::Position::Ordinary.relation(),
        true,
    )
}

pub(super) fn registration_root<'a>(
    authority: &TypeScriptAuthority,
    call: &InvocationFacet,
    args: &'a [ExpressionFacet],
) -> Option<&'a ExpressionFacet> {
    let operands = super::bootstrap_references::application_operands();
    let object =
        crate::ir::invocation_evidence::exact_positional_argument(args, operands.config, |arg| {
            matches!(arg.value, ExpressionValue::Spread(_))
        })?;
    if !matches!(object.value, ExpressionValue::Object(_))
        || !authority.admits_demanded_structure(&call.source, &call.source_hash, object)
    {
        return None;
    }
    super::application_config_providers::provider_field(object)
}
