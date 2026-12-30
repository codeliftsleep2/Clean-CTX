use super::{MemberValue, Occurrence};
use crate::{layers::meta::http::select_path_alias, semantic_intelligence::Refusal};
use std::collections::HashSet;

#[cfg(test)]
impl Occurrence {
    pub(super) fn explicit_member<'a>(
        &'a self,
        aliases: &'a [String],
        equivalent_aliases: Option<fn(&MemberValue, &MemberValue) -> bool>,
    ) -> Result<Option<&'a MemberValue>, Refusal> {
        let values = aliases.iter().filter_map(|alias| self.members.get(alias)?.eligible_value(false));
        reconcile_explicit_members(values, equivalent_aliases)
    }
}

fn reconcile_explicit_members<'a>(
    values: impl Iterator<Item = &'a MemberValue>,
    equivalent_aliases: Option<fn(&MemberValue, &MemberValue) -> bool>,
) -> Result<Option<&'a MemberValue>, Refusal> {
    let mut values = values.peekable();
    if values.peek().is_none() {
        return Ok(None);
    }
    let selected = select_path_alias(values, equivalent_aliases.is_some(), |left, right| {
        equivalent_aliases.is_some_and(|equivalent| equivalent(left, right))
    })?;
    match selected {
        MemberValue::Unprojected => Err(Refusal::MissingProof),
        _ => Ok(Some(selected)),
    }
}

fn route_strings(value: &MemberValue) -> Option<&[String]> {
    match value {
        MemberValue::String(value) => Some(std::slice::from_ref(value)),
        MemberValue::Strings(values) => Some(values),
        _ => None,
    }
}

fn equivalent_route_members(left: &MemberValue, right: &MemberValue) -> bool {
    match (route_strings(left), route_strings(right)) {
        (Some(left), Some(right)) => left == right,
        _ => left == right,
    }
}

pub(super) fn project_route_alternatives<'a>(
    written: &'a [String],
    prefixes: Option<&[crate::layers::meta::http::RouteShape<'a>]>,
    bound: std::num::NonZeroUsize,
    mut push: impl FnMut(crate::layers::meta::http::RouteShape<'a>),
) -> Result<(), crate::semantic_intelligence::Refusal> {
    use crate::layers::meta::http::RouteShape;

    let routes = distinct_written_routes(written);
    if let Some(prefixes) = prefixes.filter(|prefixes| prefixes.len() > 1) {
        // Preflight the fan-out before emitting candidates. The index still
        // applies its own limit to each method and arity partition.
        let route_limit = bound.get() / prefixes.len();
        let routes: Vec<_> = routes.take(route_limit + 1).collect();
        if routes.len() > route_limit {
            return Err(crate::semantic_intelligence::Refusal::CandidateLimit);
        }
        for route in routes {
            let shape = RouteShape::from_written(route);
            for prefix in prefixes {
                push(shape.prefixed(prefix));
            }
        }
    } else {
        for route in routes {
            let shape = RouteShape::from_written(route);
            push(match prefixes.and_then(|prefixes| prefixes.first()) {
                Some(prefix) => shape.prefixed(prefix),
                None => shape,
            });
        }
    }
    Ok(())
}

pub(super) fn distinct_written_routes(written: &[String]) -> impl Iterator<Item = &str> {
    let mut seen = HashSet::new();
    written
        .iter()
        .map(String::as_str)
        .chain(written.is_empty().then_some("/"))
        .filter(move |route| seen.insert(*route))
}

pub(super) fn merge_written_route<'a>(
    selected: &mut Option<&'a [String]>,
    route: Option<&'a [String]>,
) {
    if *selected != route {
        *selected = None;
    }
}

#[cfg(test)]
pub(super) fn select_written_route<'a>(
    occurrence: &'a Occurrence,
    recipe: &'a crate::layers::meta::http::EndpointRecipe,
) -> Option<&'a [String]> {
    select_written_route_with_count(recipe, explicit_member_count(occurrence), |name| {
        occurrence.members.get(name)
    })
}

pub(super) fn explicit_member_count(occurrence: &Occurrence) -> usize {
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|work| work.jvm_explicit_member_scans += 1);
    occurrence.members.values().filter(|member| member.explicit).count()
}

pub(super) fn select_written_route_with_count<'a>(
    recipe: &crate::layers::meta::http::EndpointRecipe,
    explicit_count: usize,
    mut read: impl FnMut(&str) -> Option<&'a super::Member>,
) -> Option<&'a [String]> {
    let members = &recipe.path_members;
    // Admitted recipes contain unique aliases. Count recognized explicit
    // members to confirm that the recipe accounts for the whole occurrence.
    if explicit_count != 0 {
        let equivalent = recipe.allow_equal_path_aliases
            .then_some(equivalent_route_members as fn(&MemberValue, &MemberValue) -> bool);
        let mut recognized = 0;
        let values = members
            .iter()
            .filter_map(|name| read(name)?.eligible_value(false))
            .inspect(|_| recognized += 1);
        let value = reconcile_explicit_members(values, equivalent).ok()??;
        if recognized != explicit_count {
            return None;
        }
        let values = route_strings(value)?;
        return (!values.is_empty()).then_some(values);
    }
    (recipe.empty_default_path
        && members.iter().all(|name| {
            read(name).and_then(|member| member.eligible_value(true)).is_some_and(|member| {
                route_strings(member).is_some_and(|values|
                    values.is_empty() || matches!(values, [value] if value.is_empty()))
            })
        }))
    .then_some(&[])
}
