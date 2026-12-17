use super::Occurrence;
use std::collections::HashSet;

pub(super) fn project_route_alternatives<'a>(
    written: &'a [String],
    prefixes: Option<&[crate::layers::meta::http::RouteShape<'a>]>,
    bound: std::num::NonZeroUsize,
    mut push: impl FnMut(crate::layers::meta::http::RouteShape<'a>),
) -> Result<(), crate::semantic_intelligence::Refusal> {
    use crate::layers::meta::http::RouteShape;

    let routes = written
        .iter()
        .map(String::as_str)
        .chain(written.is_empty().then_some("/"));
    let mut seen = HashSet::new();
    let routes = routes.filter(|route| seen.insert(*route));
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
                push(shape.clone().prefixed(prefix.clone()));
            }
        }
    } else {
        for route in routes {
            let shape = RouteShape::from_written(route);
            push(match prefixes.and_then(|prefixes| prefixes.first()) {
                Some(prefix) => shape.prefixed(prefix.clone()),
                None => shape,
            });
        }
    }
    Ok(())
}

pub(super) fn merge_written_route<'a>(
    selected: &mut Option<&'a [String]>,
    route: Option<&'a [String]>,
) {
    if *selected != route {
        *selected = None;
    }
}

pub(super) fn select_written_route<'a>(
    occurrence: &'a Occurrence,
    recipe: &crate::layers::meta::http::EndpointRecipe,
) -> Option<&'a [String]> {
    let members = &recipe.path_members;
    if occurrence
        .members
        .iter()
        .any(|(name, member)| member.explicit && !members.contains(name))
    {
        return None;
    }
    let mut explicit = members
        .iter()
        .filter_map(|name| occurrence.members.get(name))
        .filter(|member| member.explicit);
    if let Some(member) = explicit.next() {
        return (!member.values.is_empty()
            && explicit
                .all(|other| recipe.allow_equal_path_aliases && other.values == member.values))
        .then_some(member.values.as_slice());
    }
    (recipe.empty_default_path
        && members.iter().all(|name| {
            occurrence.members.get(name).is_some_and(|member| {
                member.values.is_empty()
                    || matches!(member.values.as_slice(), [value] if value.is_empty())
            })
        }))
    .then_some(&[])
}
