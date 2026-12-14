//! Operator-enrolled catalog shadow over production compilation authority.
use super::store::{self, Limits, Revision, Snapshot, Trust};
#[path = "shadow_http.rs"]
pub(crate) mod http;
#[cfg(feature = "java")]
#[path = "shadow_java.rs"]
pub(crate) mod java;
#[path = "shadow_relationships.rs"]
mod relationships;
use crate::{
    angular_meta::{
        class_role_authority::{
            CORE, SLOT, RolePackages, classify_embedded_role, declaration_facet_role,
            is_embedded_dispatch, reconcile_owner_roles, resolve_facet_role,
        },
        decorators::ClassKind,
    },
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
    num::NonZeroUsize,
    path::{Path, PathBuf},
    sync::Arc,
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
    #[serde(default)]
    http_bindings: Vec<http::Binding>,
    #[cfg(feature = "csharp")]
    evaluated_references: Option<http::ReferenceEnrollment>,
    #[cfg(feature = "java")]
    java_capture: Option<JavaEnrollments>,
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

use reload::read_approval_file;
use std::{fs::File, io::Read};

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
    http_bindings: http::Bindings,
    #[cfg(feature = "csharp")]
    evaluated_references: Option<http::ReferenceEvidence>,
    #[cfg(feature = "csharp")]
    http_candidates: NonZeroUsize,
    #[cfg(feature = "java")]
    java_captures: std::collections::HashMap<String, java::Capture>,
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

#[cfg(feature = "java")]
#[derive(Deserialize)]
#[serde(untagged)]
enum JavaEnrollments {
    Single(java::Enrollment),
    Multiple(Vec<java::Enrollment>),
}

#[cfg(feature = "java")]
fn load_java_captures(
    enrollment: Option<JavaEnrollments>,
    scope: &WorkspaceScope,
) -> Option<std::collections::HashMap<String, java::Capture>> {
    let mut captures = std::collections::HashMap::new();
    let entries = match enrollment {
        Some(JavaEnrollments::Single(entry)) => vec![entry],
        Some(JavaEnrollments::Multiple(entries)) => entries,
        None => return Some(captures),
    };
    for capture in entries.into_iter().filter_map(java::Capture::load) {
        let owner = capture.owner();
        if scope.admits(owner) && captures.insert(owner.to_owned(), capture).is_some() {
            return None;
        }
    }
    if !java::target_memberships_agree(&captures) { return None; }
    Some(captures)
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
        #[cfg(feature = "java")]
        java_captures: load_java_captures(profile.java_capture, &scope)?,
        #[cfg(feature = "csharp")]
        evaluated_references: http::load_references(
            profile.evaluated_references,
            profile.max_candidates_per_key,
        )?,
        http_bindings: http::Bindings::admit(profile.http_bindings, &scope)?,
        #[cfg(feature = "csharp")]
        http_candidates: profile.max_candidates_per_key,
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
    proved_dispatch_absences: usize,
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
    non_unique_role_owners: usize,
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
        let mut packages = RolePackages::new(&operation);
        let mut classifications = HashMap::<CanonicalDeclaration, ClassKind>::new();
        let mut composition_owners = Vec::new();
        let mut uncertain_roles = HashSet::new();
        let mut absent_roles = HashSet::new();
        let mut embedded_roles = BTreeMap::new();
        let compares_roles = plan.declares_classification(SLOT);
        for (facet_index, owner) in authority
            .declaration_facets
            .iter()
            .enumerate()
            .filter(|(_, facet)| {
                facet.declaration.source == authority.source
                    && facet.declaration.source_hash == authority.source_hash
            })
        {
            let expected = declaration_facet_role(owner, |endpoint| {
                *embedded_roles.entry(endpoint.clone()).or_insert_with(|| {
                    let proof = packages.observation(endpoint)?;
                    classify_embedded_role(endpoint, |version| proof.applies(endpoint, version))
                })
            });
            let mut occurrence_proofs = 0;
            let mut rule_origins = 0;
            let mut written = None;
            let mut proved_role_absence = false;
            let mut complete_occurrences = true;
            let results = owner.decorators.iter().enumerate().filter_map(|(index, decorator)| {
                let endpoint = match &decorator.callee.value {
                    ExpressionValue::Reference(Resolution::Resolved(endpoint)) => endpoint,
                    ExpressionValue::Reference(Resolution::Ambiguous(candidates))
                        if candidates
                            .iter()
                            .any(|candidate| {
                                plan.contains_slot(CORE, &candidate.name, SLOT)
                                    || compares_roles && is_embedded_dispatch(&candidate.name)
                            }) =>
                    {
                        return Some(Err(Refusal::CompetingProof));
                    }
                    _ => {
                        complete_occurrences = false;
                        return None;
                    }
                };
                if !plan.contains_slot(CORE, &endpoint.name, SLOT) {
                    // A removed dispatch is observable only for a recognized
                    // native occurrence. Ignore unrelated decorators.
                    if compares_roles
                        && expected.is_some()
                        && embedded_roles.get(endpoint).is_some_and(Result::is_ok)
                    {
                        outcome.proved_dispatch_absences += 1;
                        proved_role_absence = true;
                    }
                    return None;
                }
                Some(
                    resolve_facet_role(
                        &plan,
                        &mut packages,
                        (facet_index, owner),
                        index,
                        |property, proof| {
                            outcome.boolean_observations += 1;
                            if proof == Err(Refusal::MissingProof) {
                                outcome.uncovered_boolean_demands += 1;
                                outcome.uncovered_fields.insert(property.to_owned());
                            }
                        },
                    )
                    .inspect_err(|reason| {
                        if *reason == Refusal::NoApplicableRule
                            && expected.is_some()
                            && embedded_roles.get(endpoint).is_some_and(Result::is_ok)
                        {
                            proved_role_absence = true;
                        }
                    })
                    .and_then(|candidate| {
                        let (claim, origins) = candidate.into_parts();
                        let role =
                            ClassKind::from_claim(claim).ok_or(Refusal::UndeterminedApplicability)?;
                        occurrence_proofs += 1;
                        rule_origins += origins.count();
                        written = Some(decorator);
                        Ok(role)
                    }),
                )
            });
            match reconcile_owner_roles(results) {
                Ok(Some(candidate)) => {
                    outcome.role_occurrence_proofs += occurrence_proofs;
                    outcome.non_unique_role_owners += usize::from(occurrence_proofs > 1);
                    outcome.role_rule_origins += rule_origins;
                    if expected == Some(candidate) {
                        outcome.agreed += 1;
                    } else {
                        outcome.different += 1;
                    }
                    classifications.insert((&owner.declaration).into(), candidate);
                    if occurrence_proofs == 1
                        && let Some(decorator) = written
                        && matches!(candidate, ClassKind::Component | ClassKind::Module)
                    {
                        composition_owners.push((owner, decorator, candidate));
                    }
                }
                Ok(None) if expected.is_none() => {}
                Ok(None) if proved_role_absence && complete_occurrences => {
                    outcome.different += 1;
                    absent_roles.insert(CanonicalDeclaration::from(&owner.declaration));
                }
                Ok(None) => {
                    outcome.unresolved += 1;
                    uncertain_roles.insert(CanonicalDeclaration::from(&owner.declaration));
                }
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
        outcome.package_observations = packages.observation_count();
        for entity in edges.iter().flat_map(|edge| [&edge.subject, &edge.object]) {
            if entity.domain != "angular" {
                continue;
            }
            let Some(entity_role) = ClassKind::from_claim(entity.entity_type) else {
                continue;
            };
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
                Some(role) if *role == entity_role => outcome.graph_agreed += 1,
                Some(_) => outcome.graph_different += 1,
                None if absent_roles.contains(declaration) => outcome.graph_different += 1,
                None => outcome.graph_unresolved += 1,
            }
        }
        outcome.relationships = relationships::compare(
            authority,
            edges,
            &classifications,
            &uncertain_roles,
            &absent_roles,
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
        || !original.same_decorator_bindings(extended)
    {
        return false;
    }
    let witnesses: HashSet<_> = extended.witnesses.iter().collect();
    original
        .witnesses
        .iter()
        .all(|witness| witnesses.contains(witness))
}

#[path = "shadow_reload.rs"]
mod reload;

#[path = "shadow_compilation.rs"]
mod compilation;
pub(crate) use compilation::CompilationShadow;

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
