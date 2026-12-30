//! Angular-owned role admission from exact neutral TypeScript endpoints.
pub(crate) use super::class_role_reference::CORE;
pub(crate) use super::class_role_reference::SLOT;
use super::{class_role_reference::native_plan, decorators::ClassKind};
use crate::ir::typescript_resolution::declaration_facets::{DeclarationFacet, DecoratorFacet};
use crate::ir::typescript_resolution::{DeclarationId, Resolution, TypeScriptAuthority, Witness};
use crate::semantic_intelligence::{
    Refusal,
    catalog::{Atom, Plan, Resolved},
    recognition::Evidence,
    typescript::{Operation, PackageObservation},
};

pub(crate) struct RoleDecisions<'source, 'a> {
    source: &'source str,
    operation: Option<Result<Operation<'a>, Refusal>>,
    owners_by_end: Option<std::collections::HashMap<usize, Vec<&'a DeclarationFacet>>>,
    decisions: std::collections::HashMap<(usize, usize), Result<Option<ClassRole<'a>>, Refusal>>,
    role_evidence: RoleEvidence<'a>,
}

#[path = "class_role_embedded.rs"]
mod embedded;
#[cfg(feature = "angular")]
pub(crate) use embedded::{InstalledRouteProjection, InstalledRolePlan};
#[cfg(feature = "angular")]
pub(crate) fn projection_digest(class: [u8; 32], member: [u8; 32], guards: [u8; 32], resolver: Option<[u8; 32]>, targets: [Option<[u8; 32]>; 3]) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let mut digest = Sha256::new();
    let targets_enrolled = targets.iter().any(Option::is_some);
    digest.update(if targets[2].is_some() { b"angular-role-member-route-projection-v5" } else if targets_enrolled { b"angular-role-member-route-projection-v4" } else if resolver.is_some() { b"angular-role-member-route-projection-v3" } else { b"angular-role-member-route-projection-v2" });
    digest.update(class);
    digest.update(member);
    digest.update(guards);
    if targets_enrolled {
        for revision in [resolver, targets[0], targets[1]].into_iter().chain(targets[2].map(Some)) {
            digest.update([u8::from(revision.is_some())]);
            if let Some(revision) = revision { digest.update(revision); }
        }
    } else if let Some(resolver) = resolver {
        digest.update(resolver);
    }
    digest.finalize().into()
}
pub(crate) use embedded::RoleEvidence;

impl<'source, 'a> RoleDecisions<'source, 'a> {
    pub(crate) fn new(source: &'source str, authority: &'a TypeScriptAuthority) -> Self {
        Self {
            source,
            operation: None,
            owners_by_end: None,
            decisions: Default::default(),
            role_evidence: RoleEvidence::new(authority),
        }
    }

    #[cfg(feature = "angular")]
    pub(crate) fn with_installed_plan(mut self, plan: Option<&InstalledRolePlan>) -> Self {
        if let Some(plan) = plan {
            self.role_evidence.install(plan.clone());
        }
        self
    }

    pub(crate) fn role(&mut self, start: usize, raw: &str) -> Option<&ClassRole<'a>> {
        let key = self.role_key(start, raw)?;
        self.decisions.get(&key)?.as_ref().ok()?.as_ref()
    }

    #[cfg(feature = "angular")]
    pub(crate) fn role_with_targets(
        &mut self,
        start: usize,
        raw: &str,
    ) -> Option<(&ClassRole<'a>, &mut RoleEvidence<'a>)> {
        let key = self.role_key(start, raw)?;
        let role = self.decisions.get(&key)?.as_ref().ok()?.as_ref()?;
        Some((role, &mut self.role_evidence))
    }

    fn role_key(&mut self, start: usize, raw: &str) -> Option<(usize, usize)> {
        match self.decision(start, raw) {
            Ok(key) => Some(key),
            Err(reason) => {
                tracing::trace!(target: "clean_ctx::semantic_angular", start, ?reason,
                    "Angular class role refused");
                None
            }
        }
    }

    fn decision(&mut self, start: usize, raw: &str) -> Result<(usize, usize), Refusal> {
        let end = start.checked_add(raw.len()).ok_or(Refusal::MissingProof)?;
        if self.source.get(start..end) != Some(raw) {
            return Err(Refusal::DifferentIdentity);
        }
        #[cfg(test)]
        crate::work_observations_af_perf_002::update(|work| work.angular_role_requests += 1);
        let operation = self
            .operation
            .get_or_insert_with(|| {
                #[cfg(test)]
                crate::work_observations_af_perf_002::update(|work| {
                    work.angular_role_native_checks += 1
                });
                Operation::open(
                    self.role_evidence.authority,
                    self.source,
                    crate::ir::layers::typescript::SEMANTIC_INPUT_GENERATION,
                    None,
                )
            })
            .as_ref()
            .map_err(|reason| *reason)?;
        #[cfg(feature = "angular")]
        self.role_evidence.bind_operation(operation);
        let authority = operation.authority();
        let owners = self.owners_by_end.get_or_insert_with(|| {
            let mut by_end = std::collections::HashMap::<usize, Vec<_>>::new();
            for facet in &authority.declaration_facets {
                if facet.declaration.source == authority.source
                    && facet.declaration.source_hash == authority.source_hash
                {
                    by_end.entry(facet.declaration.end).or_default().push(facet);
                }
            }
            by_end
        });
        // Consumers can present different leading spans for the same class.
        // Qualify each capture before sharing the exact declaration decision.
        let mut candidates = owners
            .get(&end)
            .into_iter()
            .flatten()
            .filter(|facet| facet.declaration.start >= start);
        let owner = *candidates.next().ok_or(Refusal::MissingProof)?;
        if candidates.next().is_some() {
            return Err(Refusal::CompetingProof);
        }
        let key = (owner.declaration.start, owner.declaration.end);
        self.decisions
            .entry(key)
            .or_insert_with(|| {
                #[cfg(test)]
                crate::work_observations_af_perf_002::update(|work| {
                    work.angular_role_evaluations += 1
                });
                tracing::trace!(target: "clean_ctx::semantic_angular", start, end,
                "Evaluate Angular class role");
                let selected = self.role_evidence.select(owner)?;
                Ok(selected.map(|selection| class_role_metadata(self.source, owner, selection)))
            })
            .as_ref()
            .map(|_| key)
            .map_err(|reason| *reason)
    }
}

#[cfg_attr(test, derive(Clone))]
pub(crate) struct ClassRole<'a> {
    pub kind: ClassKind,
    pub declaration: DeclarationId,
    pub owner: &'a DeclarationFacet,
    pub decorator: &'a DecoratorFacet,
    #[cfg(feature = "angular")]
    pub selector: Option<String>,
    #[cfg(feature = "angular")]
    pub pipe_name: Option<String>,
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
    embedded_role_from_snapshot(authority, endpoint).ok()
}

fn embedded_role_from_snapshot(
    authority: &TypeScriptAuthority,
    endpoint: &DeclarationId,
) -> Result<ClassKind, Refusal> {
    embedded_role_proof(authority, endpoint).map(|(role, _)| role)
}

fn embedded_role_proof<'a>(
    authority: &'a TypeScriptAuthority,
    endpoint: &DeclarationId,
) -> Result<(ClassKind, PackageObservation<'a>), Refusal> {
    let proof =
        crate::semantic_intelligence::typescript::package_observation(authority, endpoint, CORE)?;
    let role = classify_embedded_role(endpoint, &proof)?;
    Ok((role, proof))
}

pub(crate) fn is_embedded_dispatch(export: &str) -> bool {
    native_plan().contains_slot(CORE, export, SLOT)
}

#[cfg(feature = "angular")]
pub(crate) fn embedded_class_role_digest() -> [u8; 32] {
    native_plan()
        .classification_revision(SLOT)
        .expect("embedded Angular class-role descriptor")
        .digest
}

#[cfg(feature = "angular")]
pub(crate) fn embedded_role_digest() -> [u8; 32] {
    let base = projection_digest(
        embedded_class_role_digest(),
        super::member_authority::embedded_member_digest(),
        embedded_guard_digest(),
        None,
        [None, None, None],
    );
    crate::semantic_intelligence::catalog::written_shapes::compatibility_digest(base, [false; 2], false, None)
        .expect("embedded Angular form-shape descriptors")
}

#[cfg(feature = "angular")]
pub(crate) fn embedded_guard_digest() -> [u8; 32] {
    super::route_objects::guard_profile::embedded_digest()
}

fn embedded_endpoint(resolution: &Resolution) -> Result<&DeclarationId, Refusal> {
    match resolution {
        Resolution::Resolved(endpoint) => Ok(endpoint),
        Resolution::Ambiguous(candidates)
            if candidates
                .iter()
                .any(|candidate| is_embedded_dispatch(&candidate.name)) =>
        {
            Err(Refusal::CompetingProof)
        }
        _ => Err(Refusal::MissingProof),
    }
}

pub(crate) fn classify_embedded_role(
    endpoint: &DeclarationId,
    observation: &PackageObservation<'_>,
) -> Result<ClassKind, Refusal> {
    let (role, _) = resolve_role_claim(native_plan(), endpoint, |atom| match atom {
        Atom::PackageExport => observation.applies(endpoint, None),
        Atom::ExactVersion(version) => observation.applies(endpoint, Some(version)),
        _ => Evidence::Unknown,
    })?
    .into_parts();
    Ok(*role)
}

#[cfg(feature = "angular")]
fn role_evidence<'a>(
    atom: &Atom,
    endpoint: &DeclarationId,
    observation: &PackageObservation<'_>,
    mut written_literal: impl FnMut(
        &str,
    ) -> Option<
        crate::semantic_intelligence::typescript::LiteralField<'a>,
    >,
) -> Evidence {
    use crate::semantic_intelligence::typescript::{WrittenField, WrittenLiteral};
    let compare = |matches| {
        if matches {
            Evidence::Proved
        } else {
            Evidence::Disproved
        }
    };
    match atom {
        Atom::PackageExport => observation.applies(endpoint, None),
        Atom::ExactVersion(version) => observation.applies(endpoint, Some(version)),
        Atom::WrittenBoolean { property, value } => match written_literal(property) {
            Some(WrittenField::Present(Some(WrittenLiteral::Boolean(actual)))) => {
                compare(actual == *value)
            }
            _ => Evidence::Unknown,
        },
        Atom::WrittenString { property, value } => match written_literal(property) {
            Some(WrittenField::Present(Some(WrittenLiteral::String(actual)))) => {
                compare(actual.iter().copied().eq(value.encode_utf16()))
            }
            _ => Evidence::Unknown,
        },
        Atom::WrittenPresence { property } => match written_literal(property) {
            Some(WrittenField::Present(_)) => Evidence::Proved,
            Some(WrittenField::Absent) => Evidence::Disproved,
            None => Evidence::Unknown,
        },
        Atom::NativeTypeIdentity | Atom::NativeArity(_) | Atom::WrittenInvocationIdentity | Atom::WrittenGenericArity(_)
        | Atom::JvmAnnotationBoolean { .. } | Atom::JvmAnnotationString { .. }
        | Atom::JvmFieldDescriptor(_) => Evidence::Unknown,
    }
}

#[cfg(feature = "angular")]
#[path = "class_role_catalog.rs"]
mod catalog_roles;
#[cfg(feature = "angular")]
pub(crate) use catalog_roles::RolePackages;
#[cfg(all(feature = "angular", test))]
pub(crate) use catalog_roles::{reconcile_owner_roles, resolve_facet_role, resolve_written_role};

pub(crate) fn resolve_role_claim<'a, Claim: Eq>(
    plan: &'a Plan<Claim>,
    endpoint: &crate::ir::typescript_resolution::DeclarationId,
    mut evidence: impl FnMut(&Atom) -> Evidence,
) -> Result<Resolved<'a, Claim>, Refusal> {
    if plan.declares_classification(SLOT) && !plan.contains_slot(CORE, &endpoint.name, SLOT) {
        return Err(match evidence(&Atom::PackageExport) {
            Evidence::Proved => Refusal::NoApplicableRule,
            Evidence::Disproved => Refusal::DifferentIdentity,
            Evidence::Unknown => Refusal::MissingProof,
        });
    }
    plan.classify(CORE, &endpoint.name, SLOT, evidence)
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
    let facet = authority.declaration_facet(id)?;
    declaration_facet_role(facet, |endpoint| {
        embedded_role_from_snapshot(authority, endpoint)
    })
}

pub(crate) fn declaration_facet_role<'a>(
    facet: &'a crate::ir::typescript_resolution::declaration_facets::DeclarationFacet,
    mut role_for: impl FnMut(&'a DeclarationId) -> Result<ClassKind, Refusal>,
) -> Option<ClassKind> {
    let mut role = None;
    for result in embedded_decorator_roles(facet, &mut role_for) {
        match result {
            Ok((_, kind)) if role.is_none_or(|previous| previous == kind) => role = Some(kind),
            Ok(_) | Err(Refusal::CompetingProof) => return None,
            Err(_) => {}
        }
    }
    role
}

#[cfg(feature = "angular")]
pub(crate) fn unique_decorator_role<'a>(
    authority: &TypeScriptAuthority,
    facet: &'a DeclarationFacet,
) -> Option<(&'a DecoratorFacet, ClassKind)> {
    select_class_decorator(facet, |endpoint| {
        embedded_role_from_snapshot(authority, endpoint)
    })
    .ok()
    .flatten()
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
        let mut cursor = node.walk();
        pending.extend(node.named_children(&mut cursor));
    }
    false
}

#[cfg(feature = "angular")]
pub(crate) fn has_class_role(authority: &TypeScriptAuthority) -> bool {
    authority.package_exports.iter().any(|package| {
        package.name == CORE
            && native_plan().contains_slot(CORE, package.declaration.name.as_str(), SLOT)
            && package
                .version
                .as_ref()
                .is_some_and(|version| !version.is_empty())
            && matches!(&package.public_export, Resolution::Resolved(id) if id == &package.declaration)
    })
}

/// `start` is owned by the parser's class capture, never found by text search.
#[cfg(test)]
pub(crate) fn class_role<'a>(
    source: &str,
    raw_class: &str,
    start: usize,
    authority: &'a TypeScriptAuthority,
) -> Option<ClassRole<'a>> {
    RoleDecisions::new(source, authority)
        .role(start, raw_class)
        .cloned()
}

fn class_role_metadata<'a>(
    source: &str,
    owner: &'a DeclarationFacet,
    (decorator, kind): (&'a DecoratorFacet, ClassKind),
) -> ClassRole<'a> {
    #[cfg(not(feature = "angular"))]
    let _ = source;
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
    ClassRole {
        kind,
        declaration: owner.declaration.clone(),
        owner,
        decorator,
        #[cfg(feature = "angular")]
        selector,
        #[cfg(feature = "angular")]
        pipe_name,
    }
}

fn embedded_decorator_roles<'a>(
    owner: &'a DeclarationFacet,
    mut role_for: impl FnMut(&'a DeclarationId) -> Result<ClassKind, Refusal>,
) -> impl Iterator<Item = Result<(&'a DecoratorFacet, ClassKind), Refusal>> {
    use crate::ir::typescript_resolution::declaration_facets::ExpressionValue;

    owner.decorators.iter().map(move |decorator| {
        let ExpressionValue::Reference(resolution) = &decorator.callee.value else {
            return Err(Refusal::MissingProof);
        };
        embedded_endpoint(resolution)
            .and_then(&mut role_for)
            .map(|kind| (decorator, kind))
    })
}

fn select_class_decorator<'a>(
    owner: &'a DeclarationFacet,
    role_for: impl FnMut(&'a DeclarationId) -> Result<ClassKind, Refusal>,
) -> Result<Option<(&'a DecoratorFacet, ClassKind)>, Refusal> {
    let mut refusal = None;
    let mut recognized =
        embedded_decorator_roles(owner, role_for).filter_map(|result| match result {
            Ok(role) => Some(role),
            Err(Refusal::NoApplicableRule | Refusal::DifferentIdentity) => None,
            Err(reason) => {
                if refusal.is_none() || reason == Refusal::CompetingProof {
                    refusal = Some(reason);
                }
                None
            }
        });
    let Some((decorator, kind)) = recognized.next() else {
        return refusal.map_or(Ok(None), Err);
    };
    // Metadata belongs to one written occurrence, even if roles agree.
    if recognized.next().is_some() {
        return Err(Refusal::CompetingProof);
    }
    if refusal == Some(Refusal::CompetingProof) {
        return Err(Refusal::CompetingProof);
    }
    Ok(Some((decorator, kind)))
}
