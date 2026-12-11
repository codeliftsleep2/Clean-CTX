//! Angular-owned role admission from exact neutral TypeScript endpoints.
use super::decorators::ClassKind;
use crate::ir::typescript_resolution::{Resolution, TypeScriptAuthority, Witness};

pub(crate) struct ClassRole {
    pub kind: ClassKind,
    #[cfg(feature = "angular")]
    pub selector: Option<String>,
    #[cfg(feature = "angular")]
    pub pipe_name: Option<String>,
}

const ROLE_SLOT: &str = "angular:class-role";
const CORE: &str = "@angular/core";

fn role_index() -> &'static crate::semantic_intelligence::catalog::Plan<ClassKind> {
    use crate::semantic_intelligence::catalog::{Plan, builtin_roles};
    use std::{num::NonZeroUsize, sync::OnceLock};

    static ROLES: OnceLock<Plan<ClassKind>> = OnceLock::new();
    const MAPPINGS: [(&str, ClassKind); 5] = [
        ("Component", ClassKind::Component),
        ("Injectable", ClassKind::Service),
        ("NgModule", ClassKind::Module),
        ("Directive", ClassKind::Directive),
        ("Pipe", ClassKind::Pipe),
    ];
    ROLES.get_or_init(|| {
        let package = builtin_roles(
            "angular",
            CORE,
            ROLE_SLOT,
            &MAPPINGS.map(|(api, _)| (api, api)),
        );
        Plan::compile([package], NonZeroUsize::MIN, NonZeroUsize::MIN, |claim| {
            MAPPINGS
                .iter()
                .find_map(|(api, kind)| (*api == claim).then_some(*kind))
        })
        .expect("valid built-in Angular roles")
    })
}

pub(crate) fn public_api(
    authority: &TypeScriptAuthority,
    endpoint: &crate::ir::typescript_resolution::DeclarationId,
    package_name: &str,
    export_name: &str,
) -> bool {
    use crate::semantic_intelligence::{select_exact, typescript};

    endpoint.name == export_name
        && select_exact(
            typescript::package_export(authority, endpoint, package_name),
            endpoint,
        )
        .is_ok()
}

pub(crate) fn decorator_role(
    authority: &TypeScriptAuthority,
    callee: &Resolution,
) -> Option<ClassKind> {
    let Resolution::Resolved(endpoint) = callee else {
        return None;
    };
    use crate::semantic_intelligence::catalog::Atom;

    let mut applicable =
        crate::semantic_intelligence::typescript::package_applicability(authority, endpoint, CORE);
    let (role, _) = role_index()
        .classify(CORE, &endpoint.name, ROLE_SLOT, |atom| {
            applicable(match atom {
                Atom::PackageExport => None,
                Atom::ExactVersion(version) => Some(version.as_str()),
                Atom::WrittenBoolean { .. } => {
                    return crate::semantic_intelligence::recognition::Evidence::Unknown;
                }
            })
        })
        .ok()?
        .into_parts();
    Some(*role)
}

/// A subpath claim requires consumed entry proof in addition to ownership.
pub(crate) fn public_entry_api(
    authority: &TypeScriptAuthority,
    endpoint: &crate::ir::typescript_resolution::DeclarationId,
    owner_package: &str,
    entry: &str,
    export_name: &str,
    namespace: crate::ir::typescript_resolution::Namespace,
) -> bool {
    public_entry_receipts(
        authority,
        endpoint,
        owner_package,
        entry,
        export_name,
        namespace,
    )
    .next()
    .is_some()
}

type PublicEntryReceipt<'a> = (&'a str, &'a std::path::Path, &'a str);

pub(crate) fn public_entry_receipts<'a>(
    authority: &'a TypeScriptAuthority,
    endpoint: &'a crate::ir::typescript_resolution::DeclarationId,
    owner_package: &'a str,
    entry: &'a str,
    export_name: &'a str,
    namespace: crate::ir::typescript_resolution::Namespace,
) -> impl Iterator<Item = PublicEntryReceipt<'a>> + 'a {
    authority.package_exports.iter().filter(move |package|
        endpoint.name == export_name && package.declaration == *endpoint && package.name == owner_package
        && package.version.as_ref().is_some_and(|version| !version.is_empty())
        && authority.witnesses.iter().any(|witness| matches!(witness,
            Witness::Content {path,hash} if path == &package.manifest && hash == &package.manifest_hash))
        && package.public_entries.iter().any(|proof|
            proof.route.specifier == entry && proof.namespace == namespace
            && proof.export_name == export_name && proof.route.resolution.is_ok()
            && proof.public_export == Resolution::Resolved(endpoint.clone())
            && ((proof.route.request == authority.source && proof.request_hash == authority.source_hash)
                || authority.witnesses.iter().any(|witness| matches!(witness,
                    Witness::Content {path,hash} if path == &proof.route.request && hash == &proof.request_hash)))
            && proof.route.resolution.as_ref().is_ok_and(|target|
                authority.witnesses.iter().any(|witness| matches!(witness,
                    Witness::Content {path,hash} if path == target && hash == &proof.entry_hash)))))
        .filter_map(|package| Some((
            package.version.as_deref()?,
            package.manifest.as_path(),
            package.manifest_hash.as_str(),
        )))
}

pub(crate) fn declaration_role(
    authority: &TypeScriptAuthority,
    id: &crate::ir::typescript_resolution::DeclarationId,
) -> Option<ClassKind> {
    let facet = authority
        .declaration_facets
        .iter()
        .find(|facet| facet.declaration == *id)?;
    declaration_facet_role(authority, facet)
}

pub(crate) fn declaration_facet_role(
    authority: &TypeScriptAuthority,
    facet: &crate::ir::typescript_resolution::declaration_facets::DeclarationFacet,
) -> Option<ClassKind> {
    use crate::ir::typescript_resolution::declaration_facets::ExpressionValue;

    let mut roles = facet.decorators.iter().filter_map(|decorator| {
        if let ExpressionValue::Reference(callee) = &decorator.callee.value {
            decorator_role(authority, callee)
        } else {
            None
        }
    });
    let role = roles.next()?;
    // Conflicting framework decorators cannot supply a unique class role.
    roles.all(|other| other == role).then_some(role)
}

/// Conservative producer applicability only; this grants no framework role.
#[cfg(feature = "angular")]
pub(crate) fn has_decorated_class(source: &str) -> bool {
    let Some(language) = crate::compression::language::safe_typescript_language() else {
        return false;
    };
    let mut parser = tree_sitter::Parser::new();
    if parser.set_language(&language).is_err() {
        return false;
    }
    let Some(tree) = parser.parse(source, None) else {
        return false;
    };
    let mut pending = vec![tree.root_node()];
    while let Some(node) = pending.pop() {
        if node.kind() == "decorator"
            && node.parent().is_some_and(|parent| {
                matches!(
                    parent.kind(),
                    "class_declaration" | "abstract_class_declaration" | "export_statement"
                )
            })
        {
            return true;
        }
        if matches!(
            node.kind(),
            "class_declaration" | "abstract_class_declaration"
        ) {
            let mut cursor = node.walk();
            if node
                .named_children(&mut cursor)
                .any(|child| child.kind() == "decorator")
            {
                return true;
            }
        }
        let mut cursor = node.walk();
        pending.extend(node.named_children(&mut cursor));
    }
    false
}

#[cfg(feature = "angular")]
pub(crate) fn has_class_role(authority: &TypeScriptAuthority) -> bool {
    authority.package_exports.iter().any(|package| {
        package.name == "@angular/core"
            && role_index().contains(CORE, package.declaration.name.as_str())
            && package
                .version
                .as_ref()
                .is_some_and(|version| !version.is_empty())
            && package.public_export == Resolution::Resolved(package.declaration.clone())
    })
}

/// `start` is owned by the parser's class capture, never found by text search.
pub(crate) fn class_role(
    source: &str,
    raw_class: &str,
    start: usize,
    authority: &TypeScriptAuthority,
) -> Option<ClassRole> {
    let operation = crate::semantic_intelligence::typescript::Operation::open(
        authority,
        source,
        crate::ir::layers::typescript::SEMANTIC_INPUT_GENERATION,
        None,
    )
    .ok()?;
    let authority = operation.authority();
    if source.get(start..start.checked_add(raw_class.len())?) != Some(raw_class) {
        return None;
    }
    use crate::ir::typescript_resolution::declaration_facets::ExpressionValue;
    let end = start.checked_add(raw_class.len())?;
    let owners: Vec<_> = authority
        .declaration_facets
        .iter()
        .filter(|facet| {
            facet.declaration.source == authority.source
                && facet.declaration.start >= start
                && facet.declaration.end == end
        })
        .collect();
    let [owner] = owners.as_slice() else {
        return None;
    };
    let kind = declaration_role(authority, &owner.declaration)?;
    let decorators: Vec<_> = owner
        .decorators
        .iter()
        .filter(|decorator| {
            matches!(&decorator.callee.value, ExpressionValue::Reference(resolution)
            if decorator_role(authority, resolution) == Some(kind))
        })
        .collect();
    if decorators.len() != 1 {
        return None;
    }
    #[cfg(feature = "angular")]
    let decorator = decorators[0];
    #[cfg(feature = "angular")]
    let argument = decorator
        .arguments
        .first()
        .and_then(|argument| source.get(argument.start..argument.end))
        .unwrap_or("");
    #[cfg(feature = "angular")]
    let selector = matches!(kind, ClassKind::Component | ClassKind::Directive)
        .then(|| super::decorator_args::parse_object_literal(argument).selector)
        .flatten();
    #[cfg(feature = "angular")]
    let pipe_name = (kind == ClassKind::Pipe)
        .then(|| super::decorator_args::parse_pipe_fields(argument).0)
        .flatten();
    Some(ClassRole {
        kind,
        #[cfg(feature = "angular")]
        selector,
        #[cfg(feature = "angular")]
        pipe_name,
    })
}
