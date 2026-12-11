//! Operator-enrolled catalog shadow. It observes production authority at
//! compilation without updating the semantic graph or durable fact store.
use super::{
    Atom,
    store::{self, Limits, Revision, Snapshot, Trust},
};
#[path = "shadow_relationships.rs"]
mod relationships;
use crate::{
    angular_meta::class_role_authority::declaration_facet_role,
    ir::typescript_resolution::{
        Resolution, TypeScriptAuthority, declaration_facets::ExpressionValue,
    },
    layers::meta::{
        canonical_endpoint::{CanonicalDeclaration, CanonicalEndpoint},
        semantic::SemanticEdge,
    },
    semantic_intelligence::{Refusal, typescript},
    workspace::scope::WorkspaceScope,
};
use rusqlite::{Connection, OpenFlags};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    fs::File,
    io::Read,
    num::NonZeroUsize,
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Enrollment {
    schema: u32,
    workspace: PathBuf,
    database: PathBuf,
    expected_epoch: u64,
    expected_packages: Vec<Revision>,
    approved: Vec<Approval>,
    #[serde(default)]
    delegates: Vec<Delegation>,
    revoked: BTreeSet<Revision>,
    max_packages: NonZeroUsize,
    max_package_bytes: NonZeroUsize,
    max_candidates_per_key: NonZeroUsize,
    max_expression_nodes: NonZeroUsize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Approval {
    revision: Revision,
    sha256: [u8; 32],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Delegation {
    approval_file: PathBuf,
    namespaces: BTreeSet<String>,
    native_packages: BTreeSet<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DelegatedApprovals {
    schema: u32,
    approved: Vec<Approval>,
}

const APPROVAL_FILE_BYTES: u64 = 1_048_576;

fn read_approval_file<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    if !crate::pcg::trusted_catalog_input(path, false) || !path.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(APPROVAL_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > APPROVAL_FILE_BYTES {
        return None;
    }
    serde_json::from_slice(&bytes).ok()
}

fn trust_for(profile: &Enrollment) -> Option<Trust> {
    let mut approved = BTreeMap::new();
    let mut delegated_packages = BTreeMap::new();
    for grant in &profile.approved {
        if approved
            .insert(grant.revision.clone(), grant.sha256)
            .is_some()
        {
            return None;
        }
    }
    if profile.delegates.len() > profile.max_packages.get() {
        return None;
    }
    for delegate in &profile.delegates {
        if delegate.namespaces.is_empty()
            || delegate.native_packages.is_empty()
            || delegate.namespaces.iter().any(String::is_empty)
            || delegate.native_packages.iter().any(String::is_empty)
        {
            return None;
        }
        let document: DelegatedApprovals = read_approval_file(&delegate.approval_file)?;
        if document.schema != 1 {
            return None;
        }
        let native_packages = Arc::new(delegate.native_packages.clone());
        for grant in document.approved {
            if !delegate.namespaces.contains(&grant.revision.namespace)
                || approved.contains_key(&grant.revision)
            {
                return None;
            }
            delegated_packages.insert(grant.revision.clone(), Arc::clone(&native_packages));
            approved.insert(grant.revision, grant.sha256);
        }
    }
    Some(Trust {
        approved,
        revoked: profile.revoked.clone(),
        delegated_packages,
    })
}

struct Shadow {
    workspace: PathBuf,
    database: PathBuf,
    scope: WorkspaceScope,
    active: Snapshot<String>,
}

fn prepare(
    path: &Path,
    create_database: bool,
) -> Option<(Enrollment, WorkspaceScope, Trust, Limits)> {
    let profile: Enrollment = read_approval_file(path)?;
    if profile.schema != 1
        || !crate::pcg::trusted_catalog_input(&profile.workspace, false)
        || !profile.workspace.is_dir()
        || !crate::pcg::trusted_catalog_input(&profile.database, create_database)
        || (!create_database && !profile.database.is_file())
    {
        return None;
    }
    for suffix in ["-wal", "-shm", "-journal"] {
        let mut companion = profile.database.as_os_str().to_owned();
        companion.push(suffix);
        if !crate::pcg::trusted_catalog_input(Path::new(&companion), true) {
            return None;
        }
    }
    let scope = WorkspaceScope::new(profile.workspace.to_str(), &[])?;
    if profile.expected_packages.is_empty() {
        return None;
    }
    let trust = trust_for(&profile)?;
    let limits = Limits {
        packages: profile.max_packages,
        package_bytes: profile.max_package_bytes,
        candidates: profile.max_candidates_per_key,
        expression: profile.max_expression_nodes,
    };
    Some((profile, scope, trust, limits))
}

fn enrollment(path: &Path) -> Option<Shadow> {
    let (profile, scope, trust, limits) = prepare(path, false)?;
    let mut db = Connection::open_with_flags(
        &profile.database,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()?;
    db.busy_timeout(std::time::Duration::ZERO).ok()?;
    let active = store::load(&mut db, &trust, limits, |claim| Some(claim.to_owned())).ok()?;
    if active.epoch != profile.expected_epoch || active.revisions != profile.expected_packages {
        return None;
    }
    Some(Shadow {
        workspace: profile.workspace,
        database: profile.database,
        scope,
        active,
    })
}

#[derive(Default)]
struct Comparison {
    agreed: usize,
    different: usize,
    unresolved: usize,
    graph_agreed: usize,
    graph_different: usize,
    graph_unresolved: usize,
    graph_stale: usize,
    competing: usize,
    package_observations: usize,
    boolean_observations: usize,
    uncovered_boolean_demands: usize,
    uncovered_fields: BTreeSet<String>,
    recapture_attempted: bool,
    recapture_admitted: bool,
    role_occurrence_proofs: usize,
    role_rule_origins: usize,
    relationships: relationships::Difference,
}

impl Shadow {
    fn compare_with_acquisition(
        &self,
        authority: &TypeScriptAuthority,
        source: &str,
        edges: &[SemanticEdge],
        recapture: impl FnOnce(&BTreeSet<String>) -> Option<TypeScriptAuthority>,
    ) -> Result<Comparison, Refusal> {
        let mut initial = self.compare(authority, source, edges)?;
        if initial.uncovered_fields.is_empty() || !authority.has_acquisition_scope() {
            return Ok(initial);
        }
        initial.recapture_attempted = true;
        if let Some(extended) = recapture(&initial.uncovered_fields)
            && compatible_extension(authority, &extended)
            && let Ok(mut result) = self.compare(&extended, source, edges)
        {
            result.recapture_attempted = true;
            result.recapture_admitted = true;
            return Ok(result);
        }
        // A failed extension can race a change to a dependency of the first
        // capture. Only retain the first comparison while it is current.
        typescript::Operation::open(
            authority,
            source,
            crate::ir::layers::typescript::SEMANTIC_INPUT_GENERATION,
            Some(&self.scope),
        )?;
        Ok(initial)
    }

    fn compare(
        &self,
        authority: &TypeScriptAuthority,
        source: &str,
        edges: &[SemanticEdge],
    ) -> Result<Comparison, Refusal> {
        let operation = typescript::Operation::open(
            authority,
            source,
            crate::ir::layers::typescript::SEMANTIC_INPUT_GENERATION,
            Some(&self.scope),
        )?;
        let authority = operation.authority();
        let plan = Arc::clone(&self.active.plan);
        let mut outcome = Comparison::default();
        let mut selected = BTreeMap::new();
        let mut classifications = HashMap::<CanonicalDeclaration, &str>::new();
        let mut composition_owners = Vec::new();
        let mut uncertain_roles = HashSet::new();
        for owner in authority
            .declaration_facets
            .iter()
            .filter(|facet| facet.declaration.source == authority.source)
        {
            let expected = declaration_facet_role(authority, owner).map(|role| format!("{role:?}"));
            let mut occurrence_proofs = 0;
            let mut rule_origins = 0;
            let mut written = None;
            let results = owner.decorators.iter().filter_map(|decorator| {
                let ExpressionValue::Reference(Resolution::Resolved(endpoint)) =
                    &decorator.callee.value
                else {
                    return None;
                };
                if !plan.contains("@angular/core", &endpoint.name) {
                    return None;
                }
                let applies = selected.entry(endpoint).or_insert_with(|| {
                    outcome.package_observations += 1;
                    typescript::package_applicability(authority, endpoint, "@angular/core")
                });
                let mut booleans = BTreeMap::new();
                Some(
                    plan.classify(
                        "@angular/core",
                        &endpoint.name,
                        "angular:class-role",
                        |atom| match atom {
                            Atom::PackageExport => applies(None),
                            Atom::ExactVersion(version) => applies(Some(version)),
                            Atom::WrittenBoolean { property, value } => {
                                let observed = match booleans.get(property).copied() {
                                    Some(observed) => observed,
                                    None => {
                                        outcome.boolean_observations += 1;
                                        let observed = operation.written_boolean(
                                            &owner.declaration,
                                            decorator,
                                            property,
                                            true,
                                        ).unwrap_or_else(|reason| {
                                            if reason == Refusal::MissingProof {
                                                outcome.uncovered_boolean_demands += 1;
                                                if !outcome.uncovered_fields.contains(property) {
                                                    outcome.uncovered_fields.insert(property.to_owned());
                                                }
                                            }
                                            crate::semantic_intelligence::recognition::Evidence::Unknown
                                        });
                                        booleans.insert(property.to_owned(), observed);
                                        observed
                                    }
                                };
                                if *value { observed } else { observed.negate() }
                            }
                        },
                    )
                    .map(|candidate| {
                        let (claim, origins) = candidate.into_parts();
                        occurrence_proofs += 1;
                        rule_origins += origins.count();
                        written = Some(decorator);
                        claim.as_str()
                    }),
                )
            });
            match reconcile_owner_roles(results) {
                Ok(Some(candidate)) => {
                    outcome.role_occurrence_proofs += occurrence_proofs;
                    outcome.role_rule_origins += rule_origins;
                    if expected.as_deref() == Some(candidate) {
                        outcome.agreed += 1;
                    } else {
                        outcome.different += 1;
                    }
                    classifications.insert((&owner.declaration).into(), candidate);
                    if occurrence_proofs == 1
                        && let Some(decorator) = written
                        && let Some(kind) = relationships::composition_owner(candidate)
                    {
                        composition_owners.push((owner, decorator, kind));
                    }
                }
                Ok(None) if expected.is_none() => {}
                Ok(None) => outcome.unresolved += 1,
                Err(Refusal::MissingProof | Refusal::UndeterminedApplicability) => {
                    outcome.unresolved += 1;
                    uncertain_roles.insert((&owner.declaration).into());
                }
                Err(Refusal::CompetingProof) => {
                    outcome.competing += 1;
                    outcome.different += usize::from(expected.is_some());
                    uncertain_roles.insert((&owner.declaration).into());
                }
                Err(_) => outcome.different += 1,
            }
        }
        for entity in edges.iter().flat_map(|edge| [&edge.subject, &edge.object]) {
            if entity.domain != "angular"
                || !matches!(
                    entity.entity_type,
                    "Component" | "Directive" | "Service" | "Pipe" | "Module"
                )
            {
                continue;
            }
            let Some(CanonicalEndpoint::Declaration { declaration, .. }) = &entity.canonical else {
                continue;
            };
            if declaration.source != authority.source {
                continue;
            }
            if declaration.source_hash != authority.source_hash {
                outcome.graph_stale += 1;
                continue;
            }
            match classifications.get(declaration) {
                Some(role) if *role == entity.entity_type => outcome.graph_agreed += 1,
                Some(_) => outcome.graph_different += 1,
                None => outcome.graph_unresolved += 1,
            }
        }
        outcome.relationships = relationships::compare(
            authority,
            edges,
            &classifications,
            &uncertain_roles,
            composition_owners,
        );
        Ok(outcome)
    }
}

fn compatible_extension(original: &TypeScriptAuthority, extended: &TypeScriptAuthority) -> bool {
    if extended.source != original.source
        || extended.source_route != original.source_route
        || extended.source_hash != original.source_hash
        || extended.project != original.project
        || extended.project_ownership != original.project_ownership
        || extended.compiler_version != original.compiler_version
        || extended.compiler_options != original.compiler_options
        || extended.source_only != original.source_only
    {
        return false;
    }
    let witnesses: HashSet<_> = extended.witnesses.iter().collect();
    original
        .witnesses
        .iter()
        .all(|witness| witnesses.contains(witness))
}

fn reconcile_owner_roles<'a>(
    roles: impl IntoIterator<Item = Result<&'a str, Refusal>>,
) -> Result<Option<&'a str>, Refusal> {
    let mut observed = None;
    let mut unresolved = false;
    for role in roles {
        match role {
            Ok(role) => {
                if observed.is_some_and(|known| known != role) {
                    return Err(Refusal::CompetingProof);
                }
                observed = Some(role);
            }
            Err(Refusal::NoApplicableRule) => {}
            Err(Refusal::MissingProof | Refusal::UndeterminedApplicability) => unresolved = true,
            Err(reason) => return Err(reason),
        }
    }
    if unresolved {
        return Err(Refusal::UndeterminedApplicability);
    }
    Ok(observed)
}

#[path = "shadow_reload.rs"]
mod reload;

/// Enrollment and reload control come only from the operator environment.
pub(crate) fn compare_compilation(
    authority: &TypeScriptAuthority,
    source: &str,
    authorized_roots: &[PathBuf],
    project: Option<&Path>,
    edges: &[SemanticEdge],
) {
    static READER: OnceLock<Option<reload::Reader>> = OnceLock::new();
    let Some(reader) = READER.get_or_init(|| {
        let path = std::env::var_os("CLEAN_CTX_SEMANTIC_SHADOW_PROFILE")?;
        let ticket = std::env::var_os("CLEAN_CTX_SEMANTIC_SHADOW_RELOAD_TICKET").map(PathBuf::from);
        let result = reload::Reader::open(Path::new(&path), ticket);
        if result.is_none() {
            tracing::warn!("Semantic shadow catalog enrollment was refused");
        }
        result
    }) else {
        return;
    };

    let Some((root, additional)) = authorized_roots.split_first() else {
        return;
    };
    let additional: Vec<_> = additional
        .iter()
        .filter_map(|path| path.to_str().map(str::to_owned))
        .collect();
    let Some(scope) = WorkspaceScope::new(root.to_str(), &additional) else {
        return;
    };
    let Some(owner) = authority
        .source
        .to_str()
        .filter(|owner| scope.admits(owner))
    else {
        return;
    };
    let Some(shadow) = reader.pin(owner) else {
        return;
    };
    match shadow.compare_with_acquisition(authority, source, edges, |fields| {
        authority.recapture_with_fields(source, authorized_roots, project, fields)
    }) {
        Ok(result) => tracing::debug!(
            epoch = shadow.active.epoch,
            agreed = result.agreed,
            different = result.different,
            unresolved = result.unresolved,
            graph_agreed = result.graph_agreed,
            graph_different = result.graph_different,
            graph_unresolved = result.graph_unresolved,
            graph_stale = result.graph_stale,
            competing = result.competing,
            package_observations = result.package_observations,
            boolean_observations = result.boolean_observations,
            uncovered_boolean_demands = result.uncovered_boolean_demands,
            recapture_attempted = result.recapture_attempted,
            recapture_admitted = result.recapture_admitted,
            role_occurrence_proofs = result.role_occurrence_proofs,
            role_rule_origins = result.role_rule_origins,
            relationship_agreed = result.relationships.agreed,
            relationship_missing = result.relationships.missing,
            relationship_extra = result.relationships.extra,
            relationship_unresolved = result.relationships.unresolved,
            "Semantic catalog shadow comparison",
        ),
        Err(Refusal::OutsideScope) => {}
        Err(reason) => tracing::debug!(?reason, "Semantic catalog shadow skipped"),
    }
}

#[cfg(test)]
#[path = "../../tests/semantic_intelligence/shadow_catalog.rs"]
mod tests;

/// Explicit operator installation and activation for the shadow only.
#[doc(hidden)]
#[derive(Debug, clap::Args)]
pub struct Command {
    /// Absolute path to a trusted operator enrollment file.
    #[arg(long)]
    profile: PathBuf,
    /// Create a new database. Refuses an existing file.
    #[arg(long)]
    initialize: bool,
    /// Absolute paths to package JSON files to install before activation.
    #[arg(long = "package")]
    packages: Vec<PathBuf>,
}

#[doc(hidden)]
pub fn run(command: Command) -> Result<(), Box<dyn std::error::Error>> {
    let epoch = activate(command)?;
    println!(
        "Activated shadow catalog epoch {epoch}. Advance the configured reload ticket or restart the reader."
    );
    Ok(())
}

fn activate(command: Command) -> Result<u64, Box<dyn std::error::Error>> {
    let (profile, _, trust, limits) = prepare(&command.profile, command.initialize)
        .ok_or("semantic catalog enrollment refused")?;
    if profile.expected_epoch == 0 || (command.initialize && profile.expected_epoch != 1) {
        return Err("invalid target catalog epoch".into());
    }
    let expected: BTreeSet<_> = profile.expected_packages.iter().collect();
    if expected.len() != profile.expected_packages.len()
        || expected.len() > limits.packages.get()
        || command.packages.len() > expected.len()
    {
        return Err("invalid semantic catalog activation set".into());
    }
    let mut installed = BTreeSet::new();
    let mut inputs = Vec::new();
    let read_limit = (limits.package_bytes.get() as u64)
        .checked_add(1)
        .ok_or("invalid package byte limit")?;
    for path in command.packages {
        if !crate::pcg::trusted_catalog_input(&path, false) || !path.is_file() {
            return Err("invalid catalog package path".into());
        }
        let mut bytes = Vec::new();
        File::open(&path)?
            .take(read_limit)
            .read_to_end(&mut bytes)?;
        let (id, _) = store::admit(&bytes, &trust, limits)?;
        if !expected.contains(&id) || !installed.insert(id) {
            return Err("package input is repeated or outside the planned activation".into());
        }
        inputs.push(bytes);
    }
    if command.initialize {
        if installed.len() != expected.len() {
            return Err("initial activation requires every expected package".into());
        }
        std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&profile.database)?;
    }
    let mut db = Connection::open_with_flags(
        &profile.database,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    db.busy_timeout(std::time::Duration::ZERO)?;
    if command.initialize {
        store::initialize(&mut db)?;
    }
    for bytes in inputs {
        store::install(&mut db, &bytes, &trust, limits)?;
    }
    let predecessor = (profile.expected_epoch > 1).then(|| profile.expected_epoch - 1);
    let active = store::activate(
        &mut db,
        predecessor,
        &profile.expected_packages,
        &trust,
        limits,
        |claim| Some(claim.to_owned()),
    )?;
    Ok(active.epoch)
}
