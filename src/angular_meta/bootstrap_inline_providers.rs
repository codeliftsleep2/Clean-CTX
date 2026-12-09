//! Declared inline membership on a proved bootstrap invocation; no effective providers.
use crate::ir::typescript_resolution::TypeScriptAuthority;
use crate::ir::typescript_resolution::declaration_facets::{
    ExpressionFacet, ExpressionValue, InvocationFacet,
};
use crate::layers::meta::semantic::{EntityRef, SemanticEdge, SemanticRelation};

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
        SemanticRelation::RegistersProvider,
        true,
    )
}

pub(super) fn registration_root<'a>(
    authority: &TypeScriptAuthority,
    call: &InvocationFacet,
    args: &'a [ExpressionFacet],
) -> Option<&'a ExpressionFacet> {
    if args.len() < 2
        || args[..2]
            .iter()
            .any(|arg| matches!(arg.value, ExpressionValue::Spread(_)))
    {
        return None;
    }
    let object = &args[1];
    let ExpressionValue::Object(fields) = &object.value else {
        return None;
    };
    if !authority.admits_demanded_structure(&call.source, &call.source_hash, object)
        || fields.iter().any(|(key, _)| key.is_empty())
    {
        return None;
    }
    let mut providers = fields.iter().filter(|(key, _)| key == "providers");
    let (_, value) = providers.next()?;
    if providers.next().is_some()
        || !(object.start <= value.start && value.start < value.end && value.end <= object.end)
    {
        return None;
    }
    Some(value)
}
