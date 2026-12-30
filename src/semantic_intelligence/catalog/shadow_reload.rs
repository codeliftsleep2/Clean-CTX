//! Operation-scoped pinning for the opt-in semantic shadow reader.
use super::{Refusal, Shadow, enrollment};
use std::{
    fs::File,
    io::Read,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

#[cfg(feature = "csharp")]
pub(super) type ClrRoleEnrollment = (bool, bool, bool, bool);

pub(super) struct Reader {
    scope: crate::workspace::scope::WorkspaceScope,
    class_roles_enrolled: bool,
    members_enrolled: bool,
    guards_enrolled: bool,
    resolvers_enrolled: bool,
    components_enrolled: bool,
    children_enrolled: bool,
    providers_enrolled: bool,
    forms_enrolled: [bool; 2],
    ngrx_enrolled: bool,
    #[cfg(feature = "spring_boot")]
    jvm_roles_enrolled: bool,
    #[cfg(feature = "csharp")]
    clr_roles_enrolled: ClrRoleEnrollment,
    #[cfg(feature = "csharp")]
    mvc_actions: Option<super::MvcActionEnrollment>,
    source: Source,
}

enum Source {
    Fixed(Arc<Shadow>),
    Refresh(Reload),
}

struct Reload {
    profile: PathBuf,
    ticket: PathBuf,
    workspace: PathBuf,
    database: PathBuf,
    state: Mutex<State>,
}

struct State {
    ticket: u64,
    epoch: u64,
    active: Option<Arc<Shadow>>,
}

impl Reader {
    pub(super) fn admits(&self, owner: &str) -> bool {
        self.scope.admits(owner)
    }

    #[cfg(feature = "spring_boot")]
    pub(super) fn may_have_java_capture(&self, owner: &str) -> bool {
        self.admits(owner) && match &self.source {
            Source::Fixed(active) => active.java_captures.get(owner)
                .is_some_and(super::java::Capture::may_project_metadata),
            // A successor may enroll a receipt before the comparison pins it.
            Source::Refresh(_) => true,
        }
    }

    #[cfg(feature = "csharp")]
    pub(super) fn mvc_action_enrolled(&self, owner: &str) -> bool {
        self.mvc_actions
            .as_ref()
            .is_some_and(|actions| actions.owners.contains(owner))
    }
    pub(super) fn open(profile: &Path, ticket: Option<PathBuf>) -> Option<Self> {
        let sequence = match &ticket {
            Some(path) => Some(read_ticket(path)?),
            None => None,
        };
        let initial = Arc::new(enrollment(profile)?);
        let scope = initial.scope.clone();
        let class_roles_enrolled = initial.active.plan.declares_classification(super::SLOT);
        let members_enrolled = initial.active.plan.member_revision().is_some();
        let guards_enrolled = initial.active.plan.route_guard_digest().is_some();
        let resolvers_enrolled = initial.active.plan.route_resolver_revision().is_some();
        let components_enrolled = initial.active.plan.route_component_digest().is_some();
        let providers_enrolled = initial.active.plan.route_provider_revision().is_some();
        let children_enrolled = initial.active.plan.route_target_revision(super::super::RouteTargetRole::LazyChildren).is_some();
        let forms_enrolled = initial.active.plan.form_shape_enrollment();
        let ngrx_enrolled = initial.active.plan.ngrx_factory_revision().is_some();
        #[cfg(feature = "spring_boot")]
        let jvm_roles_enrolled = initial.active.plan.has_jvm_annotation_roles();
        #[cfg(feature = "csharp")]
        let clr_roles_enrolled = (
            initial.active.plan.clr_recipe_revision(super::super::CLR_BASE_SLOT).is_some(),
            initial.active.plan.clr_recipe_revision(super::super::CLR_ATTRIBUTE_SLOT).is_some(),
            initial.active.plan.clr_recipe_revision(super::super::CLR_ENTITY_PROPERTY_SLOT).is_some(),
            initial.active.plan.clr_recipe_revision(super::super::CLR_WRITTEN_INVOCATION_SLOT).is_some(),
        );
        #[cfg(feature = "csharp")]
        let mvc_actions = initial
            .mvc_actions
            .as_ref()
            .map(|actions| actions.enrollment.clone());
        let source = match (ticket, sequence) {
            (Some(ticket), Some(sequence)) if read_ticket(&ticket) == Some(sequence) => {
                Source::Refresh(Reload {
                    profile: profile.to_path_buf(),
                    workspace: initial.workspace.clone(),
                    database: initial.database.clone(),
                    state: Mutex::new(State {
                        ticket: sequence,
                        epoch: initial.active.epoch,
                        active: Some(initial),
                    }),
                    ticket,
                })
            }
            (None, None) => Source::Fixed(initial),
            _ => return None,
        };
        Some(Self {
            scope,
            source,
            class_roles_enrolled,
            members_enrolled,
            guards_enrolled,
            resolvers_enrolled,
            components_enrolled,
            children_enrolled,
            providers_enrolled,
            forms_enrolled,
            ngrx_enrolled,
            #[cfg(feature = "spring_boot")]
            jvm_roles_enrolled,
            #[cfg(feature = "csharp")]
            clr_roles_enrolled,
            #[cfg(feature = "csharp")]
            mvc_actions,
        })
    }

    pub(super) fn pin(&self, source: &str) -> Option<Arc<Shadow>> {
        self.pin_qualified(source).ok()
    }

    #[cfg(feature = "spring_boot")]
    pub(super) fn jvm_role_plan<'a>(&self, shadow: &'a Shadow) -> &'a super::super::Plan<String> {
        if self.jvm_roles_enrolled {
            shadow.active.plan.as_ref()
        } else {
            crate::spring_meta::annotations::native_role_plan()
        }
    }

    pub(super) fn pin_qualified(&self, source: &str) -> Result<Arc<Shadow>, Refusal> {
        if !self.admits(source) {
            return Err(Refusal::OutsideScope);
        }
        let reload = match &self.source {
            Source::Fixed(active) => return Ok(Arc::clone(active)),
            Source::Refresh(reload) => reload,
        };
        let mut state = reload.state.lock().map_err(|_| Refusal::MissingProof)?;
        let Some(ticket) = read_ticket(&reload.ticket) else {
            if state.active.take().is_some() {
                tracing::warn!("Semantic shadow reload ticket unavailable");
            }
            return Err(Refusal::MissingProof);
        };
        if ticket < state.ticket {
            if state.active.take().is_some() {
                tracing::warn!("Semantic shadow reload ticket rolled back");
            }
            return Err(Refusal::Stale);
        }
        if ticket == state.ticket {
            return state.active.clone().ok_or(Refusal::MissingProof);
        }

        state.ticket = ticket;
        state.active = None;
        let Some(candidate) = enrollment(&reload.profile).filter(|candidate| {
            #[cfg(feature = "csharp")]
            if candidate
                .mvc_actions
                .as_ref()
                .map(|actions| &actions.enrollment)
                != self.mvc_actions.as_ref()
            {
                return false;
            }
            candidate.workspace == reload.workspace
                && candidate.database == reload.database
                && candidate.active.epoch > state.epoch
                && read_ticket(&reload.ticket) == Some(ticket)
        }) else {
            tracing::warn!("Semantic shadow reload refused; catalog disabled for new comparisons");
            return Err(Refusal::MissingProof);
        };
        state.epoch = candidate.active.epoch;
        let active = Arc::new(candidate);
        state.active = Some(Arc::clone(&active));
        Ok(active)
    }

    pub(super) fn role_scope(
        &self,
        owner: &str,
    ) -> Option<&crate::workspace::scope::WorkspaceScope> {
        (self.class_roles_enrolled && self.admits(owner)).then_some(&self.scope)
    }

    pub(super) fn projection_scope(
        &self,
        owner: &str,
    ) -> Option<&crate::workspace::scope::WorkspaceScope> {
        ((self.class_roles_enrolled || self.members_enrolled || self.routes_enrolled() || self.written_shapes_enrolled()) && self.admits(owner))
            .then_some(&self.scope)
    }

    pub(super) fn members_enrolled(&self) -> bool {
        self.members_enrolled
    }

    pub(super) fn guards_enrolled(&self) -> bool {
        self.guards_enrolled
    }

    pub(super) fn resolvers_enrolled(&self) -> bool {
        self.resolvers_enrolled
    }

    pub(super) fn components_enrolled(&self) -> bool { self.components_enrolled }

    pub(super) fn children_enrolled(&self) -> bool { self.children_enrolled }

    pub(super) fn providers_enrolled(&self) -> bool { self.providers_enrolled }

    pub(super) fn routes_enrolled(&self) -> bool {
        self.guards_enrolled || self.resolvers_enrolled || self.components_enrolled || self.children_enrolled || self.providers_enrolled
    }

    pub(super) fn written_shapes_enrolled(&self) -> bool { self.ngrx_enrolled || self.forms_enrolled.contains(&true) }
    pub(super) fn ngrx_enrolled(&self) -> bool { self.ngrx_enrolled }

    pub(super) fn forms_enrolled(&self) -> [bool; 2] {
        self.forms_enrolled
    }

    #[cfg(feature = "csharp")]
    pub(super) fn clr_role_scope(&self, owner: &str) -> Option<(&crate::workspace::scope::WorkspaceScope, ClrRoleEnrollment)> {
        let (base, attribute, property, invocation) = self.clr_roles_enrolled;
        ((base || attribute || property || invocation) && self.admits(owner)).then_some((&self.scope, self.clr_roles_enrolled))
    }

    pub(super) fn activation_dependencies(
        &self,
        snapshot: &Arc<Shadow>,
    ) -> Option<Vec<crate::layers::meta::semantic::SemanticDependency>> {
        use crate::layers::meta::semantic::SemanticDependency;
        self.with_current(snapshot, |ticket_current| {
            let mut dependencies = snapshot.approval_dependencies.clone();
            if let Source::Refresh(reload) = &self.source {
                let ticket = SemanticDependency::current(reload.ticket.to_str()?.to_owned());
                ticket.source_hash.as_ref()?;
                dependencies.push(ticket);
            }
            ticket_current().then_some(dependencies)
        })?
    }

    pub(super) fn with_current<R>(
        &self,
        snapshot: &Arc<Shadow>,
        operation: impl FnOnce(&dyn Fn() -> bool) -> R,
    ) -> Option<R> {
        match &self.source {
            Source::Fixed(active) => Arc::ptr_eq(active, snapshot).then(|| operation(&|| true)),
            Source::Refresh(reload) => {
                let state = reload.state.lock().ok()?;
                let ticket_current = || read_ticket(&reload.ticket) == Some(state.ticket);
                if !state
                    .active
                    .as_ref()
                    .is_some_and(|active| Arc::ptr_eq(active, snapshot))
                    || !ticket_current()
                {
                    return None;
                }
                Some(operation(&ticket_current))
            }
        }
    }
}

fn read_ticket(path: &Path) -> Option<u64> {
    if !crate::pcg::trusted_catalog_input(path, false) || !path.is_file() {
        return None;
    }
    let mut bytes = [0; 22];
    let mut length = 0;
    let mut file = File::open(path).ok()?;
    while length < bytes.len() {
        let read = file.read(&mut bytes[length..]).ok()?;
        if read == 0 {
            break;
        }
        length += read;
    }
    if length == bytes.len() {
        return None;
    }
    let text = std::str::from_utf8(&bytes[..length]).ok()?.trim();
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse::<u64>().ok().filter(|ticket| *ticket > 0)
}

const APPROVAL_FILE_BYTES: u64 = 1_048_576;

pub(super) fn read_approval_file<T: serde::de::DeserializeOwned>(
    path: &Path,
    dependencies: &mut Vec<crate::layers::meta::semantic::SemanticDependency>,
) -> Option<T> {
    let bytes = read_approval_bytes(path)?;
    let parsed = serde_json::from_slice(&bytes).ok()?;
    dependencies.push(crate::layers::meta::semantic::SemanticDependency {
        file_path: path.to_str()?.to_owned(),
        source_hash: Some(crate::cache::content_hash(&bytes)),
    });
    Some(parsed)
}

pub(super) fn read_approval_bytes(path: &Path) -> Option<Vec<u8>> {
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
    Some(bytes)
}
