//! Join enrolled JVM registrations to the independently captured declaration.
use super::super::http::JvmRegistration;
use super::Capture;
use crate::layers::meta::{
    http::{Method, RouteShape},
    semantic::SemanticDependency,
};
use crate::semantic_intelligence::candidates::BoundedBuckets;
use std::collections::{HashMap, HashSet};
use std::num::NonZeroUsize;

pub(in crate::semantic_intelligence::catalog::shadow) struct VerifiedService {
    membership_guard: Option<super::super::http::MembershipGuard>,
    witnesses: Vec<SemanticDependency>,
    registrations: BoundedBuckets<(Method, Option<usize>), JvmRegistration>,
    revisions: HashMap<(Method, Option<usize>), String>,
}

impl VerifiedService {
    pub(in crate::semantic_intelligence::catalog::shadow) fn membership_guard(
        &self,
    ) -> Option<&super::super::http::MembershipGuard> {
        self.membership_guard.as_ref()
    }

    pub(in crate::semantic_intelligence::catalog::shadow) fn proves_unique_route(
        &self,
        registration: &JvmRegistration,
        path: &[&str],
    ) -> bool {
        if !matches!(
            self.registrations.get_scoped(&(registration.method, None)),
            Ok(None)
        ) {
            return false;
        }
        let Ok(Some(rows)) = self
            .registrations
            .get_scoped(&(registration.method, Some(path.len())))
        else {
            return false;
        };
        let mut matches = rows.iter().filter(|row| {
            RouteShape::from_runtime_template(&row.route_template).matches_fixed_path(path)
        });
        matches.next() == Some(registration) && matches.next().is_none()
    }

    pub(in crate::semantic_intelligence::catalog::shadow) fn witnesses(
        &self,
    ) -> &[SemanticDependency] {
        &self.witnesses
    }

    pub(in crate::semantic_intelligence::catalog::shadow) fn partition_revision(
        &self,
        method: Method,
        arity: Option<usize>,
    ) -> Option<&str> {
        let key = (method, arity);
        self.registrations.get_scoped(&key).ok()?;
        Some(self.revisions.get(&key).map_or("empty", String::as_str))
    }
}

#[derive(PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::semantic_intelligence::catalog::shadow::java) struct ServiceInventory {
    observation: crate::layers::meta::semantic::SemanticDependency,
    registrations: usize,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ObservedService {
    schema: u32,
    service: String,
    project: std::path::PathBuf,
    target: String,
    membership_revision: String,
    compile_roots: Vec<std::path::PathBuf>,
    build_observation: SemanticDependency,
    compile_classpath: SemanticDependency,
    runtime_configuration: SemanticDependency,
    registrations: Vec<JvmRegistration>,
}

#[derive(serde::Deserialize)]
struct BuildRoots {
    schema: u32,
    release: u16,
    project_file: std::path::PathBuf,
    project_sha256: String,
    compile_classpath_sha256: String,
    #[serde(default)]
    model_inputs: Vec<SemanticDependency>,
    target: String,
    compile_roots: Vec<std::path::PathBuf>,
    sources: Vec<SemanticDependency>,
    archives: Vec<SemanticDependency>,
}

fn registration_key(
    row: &JvmRegistration,
) -> (
    &std::path::Path,
    usize,
    crate::layers::meta::http::Method,
    &str,
) {
    (
        &row.declaration.source,
        row.declaration.start,
        row.method,
        &row.route_template,
    )
}

pub(super) fn valid_runtime_witnesses(witnesses: &[SemanticDependency]) -> bool {
    let mut paths = HashSet::new();
    witnesses.iter().all(|witness| {
        std::path::Path::new(&witness.file_path).is_absolute()
            && witness
                .source_hash
                .as_deref()
                .is_some_and(super::hash_valid)
            && paths.insert(witness.file_path.as_str())
    })
}

pub(in crate::semantic_intelligence::catalog::shadow) fn verify_service_inventory(
    primary: &Capture,
    captures: &HashMap<String, Capture>,
    service: &str,
    bound: NonZeroUsize,
    source_work_limit: usize,
) -> Option<VerifiedService> {
    let deployment = primary.deployment.as_ref()?;
    if deployment.service != service {
        return None;
    }
    let inventory = deployment.inventory.as_ref()?;
    let identity = target_identity(primary)?;
    let (project, target_identity, membership_revision) = identity;
    let target = primary.evaluated_target.as_ref()?;
    if target.sources.is_empty() || target.sources.len() > source_work_limit {
        return None;
    }
    let path = std::path::Path::new(&inventory.observation.file_path);
    if !path.is_absolute() {
        return None;
    }
    let bytes = super::super::super::reload::read_approval_bytes(path)?;
    if inventory.observation.source_hash.as_deref()
        != Some(crate::cache::content_hash(&bytes).as_str())
    {
        return None;
    }
    let observed = serde_json::from_slice::<ObservedService>(&bytes).ok()?;
    if observed.schema != 1
        || observed.service != service
        || !matches_project(&observed.project, project)
        || observed.target != target_identity
        || observed.membership_revision != membership_revision
        || observed.registrations.len() != inventory.registrations
        || !std::path::Path::new(&observed.build_observation.file_path).is_absolute()
        || !observed
            .build_observation
            .source_hash
            .as_deref()
            .is_some_and(super::hash_valid)
        || !std::path::Path::new(&observed.runtime_configuration.file_path).is_absolute()
        || !observed
            .runtime_configuration
            .source_hash
            .as_deref()
            .is_some_and(super::hash_valid)
        || observed.registrations.iter().any(|registration| {
            registration.runtime_configuration != observed.runtime_configuration
        })
    {
        return None;
    }
    let project_root = project.parent()?;
    let mut roots = HashSet::new();
    if observed.compile_roots.is_empty()
        || observed
            .compile_roots
            .iter()
            .any(|root| !root.starts_with(project_root) || !roots.insert(root.as_path()))
    {
        return None;
    }
    let build = super::super::super::reload::read_approval_bytes(std::path::Path::new(
        &observed.build_observation.file_path,
    ))?;
    if observed.build_observation.source_hash.as_deref()
        != Some(crate::cache::content_hash(&build).as_str())
    {
        return None;
    }
    let mut build: BuildRoots = serde_json::from_slice(&build).ok()?;
    if build.sources.len() != target.sources.len() {
        return None;
    }
    for source in &mut build.sources {
        if !std::path::Path::new(&source.file_path).is_absolute() {
            return None;
        }
        source.file_path = crate::dictionary::path::canonical_identity_key(&source.file_path);
    }
    build
        .sources
        .sort_unstable_by(|left, right| left.file_path.cmp(&right.file_path));
    if build.schema != 1
        || !matches_project(&build.project_file, project)
        || build.target != target_identity
        || !super::hash_valid(&build.project_sha256)
        || !super::hash_valid(&build.compile_classpath_sha256)
        || !std::path::Path::new(&observed.compile_classpath.file_path).is_absolute()
        || observed.compile_classpath.source_hash.as_deref()
            != Some(build.compile_classpath_sha256.as_str())
        || !valid_runtime_witnesses(&build.model_inputs)
        || build.compile_roots != observed.compile_roots
        || build.sources != target.sources
    {
        return None;
    }
    let mut build_archives = HashMap::new();
    for archive in &build.archives {
        let hash = archive
            .source_hash
            .as_deref()
            .filter(|hash| super::hash_valid(hash))?;
        if build_archives
            .insert(archive.file_path.as_str(), hash)
            .is_some()
        {
            return None;
        }
    }
    let mut registrations: HashMap<_, _> = observed
        .registrations
        .iter()
        .map(|row| (registration_key(row), row))
        .collect();
    if registrations.len() != observed.registrations.len() {
        return None;
    }
    let mut witnesses = HashSet::from([
        (
            inventory.observation.file_path.as_str(),
            inventory.observation.source_hash.as_deref(),
        ),
        (
            observed.runtime_configuration.file_path.as_str(),
            observed.runtime_configuration.source_hash.as_deref(),
        ),
    ]);
    for source in &target.sources {
        let capture = captures.get(&source.file_path)?;
        if capture.source != *source || self::target_identity(capture) != Some(identity) {
            return None;
        }
        if !capture
            .dependency_witnesses
            .contains(&observed.build_observation)
            || !capture
                .dependency_witnesses
                .contains(&observed.compile_classpath)
            || !build
                .model_inputs
                .iter()
                .all(|model| capture.dependency_witnesses.contains(model))
            || capture.release != build.release
            || capture.archives.len() != build_archives.len()
            || !capture.archives.iter().all(|(path, hash)| {
                build_archives.get(path.as_str()).copied() == Some(hash.as_str())
            })
            || !capture.dependency_witnesses.iter().any(|input| {
                input.source_hash.as_deref() == Some(build.project_sha256.as_str())
                    && matches_project(std::path::Path::new(&input.file_path), project)
            })
        {
            return None;
        }
        let deployment = capture.deployment.as_ref().filter(|deployment| {
            deployment.service == service && deployment.inventory.as_ref() == Some(inventory)
        })?;
        witnesses.extend(
            std::iter::once(&capture.source)
                .chain(&capture.inputs)
                .chain(&capture.dependency_witnesses)
                .chain(&deployment.runtime_witnesses)
                .chain(std::iter::once(deployment.witness.as_ref()?))
                .chain(
                    deployment
                        .registrations
                        .iter()
                        .flat_map(|row| [&row.image, &row.runtime_configuration]),
                )
                .map(|input| (input.file_path.as_str(), input.source_hash.as_deref())),
        );
        if !deployment
            .registrations
            .iter()
            .all(|row| registrations.remove(&registration_key(row)) == Some(row))
        {
            return None;
        }
    }
    let sources = target
        .sources
        .iter()
        .map(|source| source.file_path.clone())
        .collect();
    if !registrations.is_empty()
        || !source_membership_current(&observed.compile_roots, &sources, source_work_limit)
        || !SemanticDependency::revisions_current(witnesses.iter().copied())
    {
        return None;
    }
    let mut witnesses: Vec<_> = witnesses.into_iter().collect();
    witnesses.sort_unstable();
    let witnesses = witnesses
        .into_iter()
        .map(|(file_path, source_hash)| SemanticDependency {
            file_path: file_path.to_owned(),
            source_hash: source_hash.map(str::to_owned),
        })
        .collect();
    let mut service =
        VerifiedService::from_registrations(observed.registrations, witnesses, bound)?;
    let roots = observed.compile_roots;
    service.membership_guard = Some(std::sync::Arc::new(move || {
        source_membership_current(&roots, &sources, source_work_limit)
    }));
    Some(service)
}

fn matches_project(path: &std::path::Path, project: &std::path::Path) -> bool {
    path == project
        || (path.is_absolute()
            && path.to_str().is_some_and(|path| {
                std::path::Path::new(&crate::dictionary::path::canonical_identity_key(path))
                    == project
            }))
}

fn source_membership_current(
    roots: &[std::path::PathBuf],
    expected: &HashSet<String>,
    work_limit: usize,
) -> bool {
    let mut found = HashSet::new();
    let mut remaining = work_limit;
    roots.iter().all(|root| {
        if !crate::pcg::trusted_catalog_input(root, false) || !root.is_dir() {
            return false;
        }
        ignore::WalkBuilder::new(root)
            .standard_filters(false)
            .follow_links(false)
            .build()
            .all(|entry| {
                let Some(next) = remaining.checked_sub(1) else {
                    return false;
                };
                remaining = next;
                let Ok(entry) = entry else { return false };
                let Some(kind) = entry.file_type() else {
                    return false;
                };
                if !crate::pcg::trusted_catalog_input(entry.path(), false) {
                    return false;
                }
                if kind.is_dir() {
                    return true;
                }
                if !kind.is_file() {
                    return false;
                }
                if entry.path().extension().is_none_or(|ext| ext != "java") {
                    return true;
                }
                let Some(path) = entry.path().to_str() else {
                    return false;
                };
                let owner = crate::dictionary::path::canonical_identity_key(path);
                if !expected.contains(owner.as_str()) {
                    return false;
                }
                found.insert(owner);
                true
            })
    }) && found.len() == expected.len()
}

impl VerifiedService {
    pub(in crate::semantic_intelligence::catalog::shadow::java) fn from_registrations(
        registrations: Vec<JvmRegistration>,
        witnesses: Vec<SemanticDependency>,
        bound: NonZeroUsize,
    ) -> Option<Self> {
        let mut by_route = BoundedBuckets::empty();
        let mut keys = HashSet::new();
        for row in registrations {
            let arity = RouteShape::from_runtime_template(&row.route_template).arity();
            let key = (row.method, arity);
            keys.insert(key);
            by_route.insert_scoped(key, row, bound);
        }
        let revisions = keys
            .into_iter()
            .filter_map(|key| by_route.get(&key).map(|rows| (key, rows)))
            .map(|(key, rows)| {
                let mut encoded = rows
                    .iter()
                    .map(serde_json::to_vec)
                    .collect::<Result<Vec<_>, _>>()
                    .ok()?;
                encoded.sort_unstable();
                let bytes = serde_json::to_vec(&encoded).ok()?;
                Some((key, crate::cache::content_hash(&bytes)))
            })
            .collect::<Option<HashMap<_, _>>>()?;
        Some(Self {
            membership_guard: None,
            witnesses,
            registrations: by_route,
            revisions,
        })
    }
}

pub(in crate::semantic_intelligence::catalog::shadow) fn target_identity(
    capture: &Capture,
) -> Option<(&std::path::Path, &str, &str)> {
    let target = capture.evaluated_target.as_ref()?;
    Some((
        capture.project_file.as_deref()?,
        &target.identity,
        &target.membership_revision,
    ))
}

pub(in crate::semantic_intelligence::catalog::shadow) fn target_capture_coverage<'a>(
    primary: &'a Capture,
    captures: &HashMap<String, Capture>,
    source_limit: usize,
) -> Option<(&'a std::path::Path, &'a str, &'a str)> {
    let identity = target_identity(primary)?;
    let target = primary.evaluated_target.as_ref()?;
    if target.sources.is_empty() || target.sources.len() > source_limit {
        return None;
    }
    target
        .sources
        .iter()
        .all(|source| {
            captures.get(&source.file_path).is_some_and(|capture| {
                capture.source == *source && target_identity(capture) == Some(identity)
            })
        })
        .then_some(identity)
}

pub(in crate::semantic_intelligence::catalog::shadow) fn target_sources(
    capture: &Capture,
) -> impl Iterator<Item = &str> {
    capture.evaluated_target.iter().flat_map(|target| {
        target
            .sources
            .iter()
            .map(|source| source.file_path.as_str())
    })
}

pub(in crate::semantic_intelligence::catalog::shadow) fn corroborate<'a>(
    capture: &'a Capture,
    declaration: &crate::layers::meta::canonical_endpoint::CanonicalDeclaration,
    service: &str,
    method: crate::layers::meta::http::Method,
    route: &crate::layers::meta::http::RouteShape<'_>,
    current: &mut Option<bool>,
) -> Option<&'a JvmRegistration> {
    use crate::layers::meta::http::RouteShape;
    let deployment = capture
        .deployment
        .as_ref()
        .filter(|receipt| receipt.service == service)?;
    let rows = deployment.by_method.get(&(declaration.start, method))?;
    let mut compatible = rows
        .iter()
        .map(|&index| &deployment.registrations[index])
        .filter(|row| {
            row.declaration == *declaration
                && RouteShape::from_runtime_template(&row.route_template) == *route
        });
    let registration = compatible.next()?;
    if compatible.next().is_some() || !*current.get_or_insert_with(|| deployment.is_current()) {
        return None;
    }
    tracing::trace!(target: "clean_ctx::semantic_http", service, method = %method,
        action_start = declaration.start, "JVM registration corroborates artifact candidate");
    Some(registration)
}

pub(in crate::semantic_intelligence::catalog::shadow::java) fn matches_capture(
    capture: &Capture,
    registrations: &[JvmRegistration],
) -> bool {
    // Capture decoding verifies that all occurrences for a written method
    // agree. Index declarations once before comparing runtime registrations.
    let methods: HashMap<_, _> = capture
        .methods
        .values()
        .map(|method| ((method.start, method.end), method))
        .collect();
    let mut observed = HashSet::new();
    registrations.iter().all(|row| {
        let source = &row.declaration;
        source.kind == "method_declaration"
            && source
                .source
                .to_str()
                .is_some_and(|owner| capture.matches_source(owner, &source.source_hash))
            && methods
                .get(&(source.start, source.end))
                .is_some_and(|method| {
                    method.name == source.name
                        && method.name == row.method_name
                        && method.binary_type == row.binary_owner
                        && method.descriptor.as_deref() == Some(row.descriptor.as_str())
                })
            && observed.insert((
                source.start,
                source.end,
                row.method,
                row.route_template.as_str(),
            ))
    })
}
