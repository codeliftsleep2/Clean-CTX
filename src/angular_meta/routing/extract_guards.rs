//! Written Angular Router guard and resolver presentation.

use super::{GuardDecl, ResolverDecl, RouteShape, fields};
use crate::meta_util::LexicalRegions;

pub(super) fn extract_declarations(
    source: &str,
    shape: &mut RouteShape,
    regions: &LexicalRegions,
) {
    let reference = fields::fields();
    let classes = std::cell::OnceCell::new();
    let class_before = |position| {
        let classes = classes.get_or_init(|| class_names(source, regions));
        let end = classes.partition_point(|(offset, _)| *offset < position);
        classes[..end].last().map_or("?", |(_, name)| *name).to_owned()
    };

    for position in written_occurrences(source, "implements", regions, false) {
        let after = &source[position + "implements".len()..];
        let line_end = after.find(['\n', '{']).unwrap_or(after.len());
        let mut kinds = after[..line_end].split(',').map(str::trim)
            .filter(|kind| kind.starts_with(reference.written_guard_prefix)).peekable();
        if kinds.peek().is_some() {
            let name = class_before(position);
            shape.guards.extend(kinds.map(|kind| GuardDecl { name: name.clone(), kind: kind.to_owned() }));
        }
    }
    for position in written_occurrences(source, reference.written_guard_function, regions, true) {
        shape.guards.push(GuardDecl {
            name: variable_before(&source[..position]).to_owned(),
            kind: reference.written_guard_function.to_owned(),
        });
    }
    for position in written_occurrences(source, reference.written_resolver_interface, regions, false) {
        shape.resolvers.push(ResolverDecl { name: class_before(position) });
    }
    for position in written_occurrences(source, reference.written_resolver_function, regions, true) {
        shape.resolvers.push(ResolverDecl { name: variable_before(&source[..position]).to_owned() });
    }
}

fn written_occurrences<'a>(
    source: &'a str,
    signal: &'a str,
    regions: &'a LexicalRegions,
    exclude_imports: bool,
) -> impl Iterator<Item = usize> + 'a {
    source.match_indices(signal).filter_map(move |(position, _)| {
        if regions.contains(position) {
            return None;
        }
        let line_start = source[..position].rfind('\n').map_or(0, |index| index + 1);
        let prefix = source[line_start..position].trim_start();
        (!prefix.starts_with("//") && !prefix.starts_with('*')
            && !(exclude_imports && prefix.contains("import"))).then_some(position)
    })
}

fn class_names<'a>(source: &'a str, regions: &LexicalRegions) -> Vec<(usize, &'a str)> {
    #[cfg(test)]
    crate::work_observations_af_perf_002::update(|counts| counts.angular_route_class_name_scans += 1);
    let mut classes = Vec::new();
    for line in source.lines() {
        if line.trim_start().starts_with("//") || line.trim_start().starts_with('*') {
            continue;
        }
        let mut words = line.split_whitespace();
        while let Some(word) = words.next() {
            if word != "class" {
                continue;
            }
            let offset = word.as_ptr() as usize - source.as_ptr() as usize;
            if !regions.contains(offset)
                && let Some(name) = words.clone().next()
            {
                classes.push((offset, name.trim_end_matches('{')));
            }
        }
    }
    classes
}

fn variable_before(prefix: &str) -> &str {
    prefix.split_whitespace().last().map(|name| name.trim_end_matches(':').trim())
        .filter(|name| !name.is_empty() && *name != ":").unwrap_or("?")
}
