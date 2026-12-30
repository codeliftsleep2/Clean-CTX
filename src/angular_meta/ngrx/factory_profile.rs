use std::collections::BTreeMap;
#[cfg(not(feature = "typescript"))]
use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Role {
    Action,
    LegacyAction,
    Selector,
    Reducer,
    Effect,
    Feature,
    EntityAdapter,
    EntityCollection,
    EffectActionFilter,
    ReducerHandler,
    EffectOutputTransform,
    StoreReceiver,
    StoreRegistration,
    SelectorOperator,
    DispatchMethod,
    RegistrationMethod,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Definition {
    name: String,
    module: Option<String>,
    role: Role,
    written: Option<Written>,
    registration: Option<Registration>,
    #[serde(default)]
    detect_call: bool,
    entity_options: Option<EntityOptions>,
    effect_options: Option<BTreeMap<String, EffectOption>>,
    effect_chain: Option<EffectChain>,
    discriminant: Option<String>,
    feature_name_property: Option<String>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct EffectChain {
    service_operators: Vec<String>,
    error_operator: String,
    error_wrapper: String,
}

impl EffectChain {
    fn compile(mut self) -> Option<Self> {
        let mut names = std::collections::BTreeSet::new();
        if self.service_operators.is_empty()
            || !self.service_operators.iter().chain([&self.error_operator, &self.error_wrapper])
                .all(|name| super::extract::typescript_identifier(name) && names.insert(name.as_str()))
        {
            return None;
        }
        for operator in self.service_operators.iter_mut().chain([&mut self.error_operator, &mut self.error_wrapper]) {
            operator.push('(');
        }
        Some(self)
    }
}

pub(super) struct LegacyAction<'a> {
    pub(super) interface: &'a str,
    pub(super) module: &'a str,
    pub(super) discriminant: &'a str,
}

#[derive(Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum EffectOption {
    DispatchEnabled,
    Boolean,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct EntityOptions {
    pub(super) select_id: String,
    pub(super) sort_comparer: String,
    pub(super) selectors: Vec<String>,
}

#[derive(Clone, Copy, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Registration {
    pub(super) argument: u32,
    pub(super) project_reducer: bool,
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "snake_case")]
enum Written {
    Assignment,
    AssignedCall,
    Call,
    ObjectCall,
    RegistrationCall,
    AssignedGeneric,
    Generic,
}

impl Written {
    fn supports(&self, role: Role) -> bool {
        matches!((self, role),
            (Self::Assignment, Role::Action)
            | (Self::AssignedCall, Role::Selector | Role::Effect)
            | (Self::Call, Role::Reducer | Role::ReducerHandler | Role::EffectActionFilter | Role::EffectOutputTransform)
            | (Self::ObjectCall, Role::Feature)
            | (Self::RegistrationCall, Role::RegistrationMethod)
            | (Self::AssignedGeneric, Role::EntityAdapter)
            | (Self::Generic, Role::EntityCollection))
    }
}

pub(crate) struct Profile {
    definitions: BTreeMap<String, Definition>,
    written: BTreeMap<Role, (String, String)>,
    store_registration: String,
    store_receiver: String,
    store_annotation: String,
    dispatch_method: String,
    selector_operator: String,
    store_sites: [String; 6],
    detection: Vec<String>,
    entity_adapter: String,
    written_dispatch_disabled: String,
    effect_chain: EffectChain,
    feature_name_property: String,
    legacy_interface: String,
}

pub(crate) fn profile() -> &'static Profile {
    #[cfg(feature = "typescript")]
    {
        crate::semantic_intelligence::catalog::written_shapes::embedded_ngrx_plan()
            .ngrx_factory_profile().expect("valid NgRx factory definitions")
    }
    #[cfg(not(feature = "typescript"))]
    {
        static PROFILE: OnceLock<Profile> = OnceLock::new();
        PROFILE.get_or_init(|| Profile::compile(include_str!("factory-reference.json")).expect("valid NgRx factory definitions"))
    }
}

impl Profile {
    pub(crate) fn compile(source: &str) -> Option<Self> {
        let rows: Vec<Definition> = serde_json::from_str(source).ok()?;
        let mut definitions = BTreeMap::new();
        for mut definition in rows {
            let valid = !definition.name.trim().is_empty()
                && definition.module.as_ref().is_none_or(|module| !module.is_empty())
                && definition.written.as_ref().is_none_or(|written| written.supports(definition.role))
                && (definition.role == Role::EffectOutputTransform) == definition.module.is_none()
                && (definition.role == Role::RegistrationMethod) == definition.registration.is_some()
                && (definition.role == Role::EntityAdapter) == definition.entity_options.is_some()
                && (definition.role == Role::Effect) == definition.effect_options.is_some()
                && (definition.role == Role::Effect && definition.written.is_some())
                    == definition.effect_chain.is_some()
                && (definition.role == Role::LegacyAction) == definition.discriminant.is_some()
                && definition.discriminant.as_ref().is_none_or(|member| !member.is_empty())
                && (definition.role == Role::Feature) == definition.feature_name_property.is_some()
                && definition.feature_name_property.as_ref().is_none_or(|name| !name.is_empty());
            if !valid {
                return None;
            }
            if let Some(options) = &definition.effect_options {
                dispatch_option(options)?;
            }
            if let Some(chain) = definition.effect_chain.take() {
                definition.effect_chain = Some(chain.compile()?);
            }
            if definitions.insert(definition.name.clone(), definition).is_some() {
                return None;
            }
        }
        let rows = &definitions;
        let unique_identity = |role| {
            let mut names = rows
                .iter()
                .filter_map(|(name, definition)| (definition.role == role).then_some(name));
            let name = names.next()?;
            names.next().is_none().then(|| name.clone())
        };
        let store_registration = unique_identity(Role::StoreRegistration)?;
        let registration_module = rows.get(&store_registration)?.module.as_deref()?;
        let store_receiver = unique_identity(Role::StoreReceiver)?;
        let dispatch_method = unique_identity(Role::DispatchMethod)?;
        let selector_operator = unique_identity(Role::SelectorOperator)?;
        let pipe = super::super::rx::reference::pipe();
        let mut written = BTreeMap::new();
        let mut detection = Vec::new();
        let mut packages = std::collections::BTreeSet::new();
        for (name, definition) in rows {
            // The registration operator qualifies the receiver and method
            // against the same consumed import. A mixed recipe is unreachable.
            if definition.role == Role::RegistrationMethod
                && definition.module.as_deref() != Some(registration_module)
            {
                return None;
            }
            if let Some(module) = &definition.module {
                packages.insert(module);
            }
            if definition.detect_call {
                detection.push(format!("{name}("));
            }
            let pattern = match definition.written {
                Some(Written::Assignment) => format!(" = {name}"),
                Some(Written::AssignedCall) => format!(" = {name}("),
                Some(Written::Call) => format!("{name}("),
                Some(Written::ObjectCall) => format!("{name}({{"),
                Some(Written::RegistrationCall) => format!("{store_registration}.{name}("),
                Some(Written::AssignedGeneric) => format!(" = {name}<"),
                Some(Written::Generic) => format!("{name}<"),
                None => continue,
            };
            if written.insert(definition.role, (name.clone(), pattern)).is_some() {
                return None;
            }
        }
        for package in packages {
            detection.extend([format!("from '{package}'"), format!("from \"{package}\"")]);
        }
        let entity_adapter = unique_identity(Role::EntityAdapter)?;
        let feature = unique_identity(Role::Feature)?;
        let feature_name_property = rows.get(&feature)?.feature_name_property.as_deref()?;
        let legacy_interface = unique_identity(Role::LegacyAction)?;
        // Every ordinary written consumer requires its principal recipe. Extra
        // native identities can still share the same role without a written recipe.
        for role in [Role::Action, Role::Selector, Role::Reducer, Role::Effect,
            Role::Feature, Role::EntityAdapter, Role::EntityCollection,
            Role::EffectActionFilter, Role::ReducerHandler, Role::EffectOutputTransform,
            Role::RegistrationMethod] {
            if !written.contains_key(&role) {
                return None;
            }
        }
        let written_effect = &written.get(&Role::Effect)?.0;
        let dispatch_option = dispatch_option(rows.get(written_effect)?.effect_options.as_ref()?)?;
        let written_dispatch_disabled = format!("{dispatch_option}: false");
        let feature_name_property = format!("{feature_name_property}:");
        let effect_chain = definitions.get_mut(written_effect)?.effect_chain.take()?;
        let store_annotation = format!(": {store_receiver}<");
        let store_sites = [
            format!("this.store.{dispatch_method}("),
            format!("store.{dispatch_method}("),
            format!("this.store.{selector_operator}("),
            format!("store.{selector_operator}("),
            format!("this.store.{pipe}({selector_operator}("),
            format!("store.{pipe}({selector_operator}("),
        ];
        Some(Self {
            store_registration,
            store_receiver,
            store_annotation,
            dispatch_method,
            selector_operator,
            store_sites,
            definitions,
            written,
            detection,
            entity_adapter,
            written_dispatch_disabled,
            effect_chain,
            feature_name_property,
            legacy_interface,
        })
    }

    pub(super) fn store_registration(&self) -> &str {
        &self.store_registration
    }

    pub(super) fn registration(&self, name: &str) -> Option<Registration> {
        self.definitions.get(name)?.registration
    }

    pub(super) fn store_receiver(&self) -> &str {
        &self.store_receiver
    }

    pub(super) fn selector_operator(&self) -> &str {
        &self.selector_operator
    }

    pub(super) fn dispatch_method(&self) -> &str {
        &self.dispatch_method
    }

    pub(super) fn matches(&self, module: &str, name: &str, role: Role) -> bool {
        self.definitions.get(name).is_some_and(|definition| {
            definition.role == role && match definition.module.as_deref() {
                Some(expected) => expected == module,
                None => super::super::rx::packages::operator_package(module),
            }
        })
    }
    pub(super) fn legacy_action(&self) -> LegacyAction<'_> {
        let definition = &self.definitions[&self.legacy_interface];
        LegacyAction {
            interface: &self.legacy_interface,
            module: definition.module.as_deref().expect("validated action package"),
            discriminant: definition.discriminant.as_deref().expect("validated action discriminant"),
        }
    }

    pub(crate) fn detects(&self, source: &str) -> bool {
        self.detection.iter().any(|pattern| source.contains(pattern))
    }

    pub(super) fn entity_options(&self) -> &EntityOptions {
        self.definitions[&self.entity_adapter].entity_options.as_ref().expect("validated entity options")
    }

    pub(super) fn store_annotation(&self) -> &str {
        &self.store_annotation
    }

    pub(super) fn store_sites(&self) -> &[String; 6] {
        &self.store_sites
    }

    pub(super) fn written_pattern(&self, role: Role) -> &str {
        &self.written[&role].1
    }

    pub(super) fn written_dispatch_disabled(&self) -> &str {
        &self.written_dispatch_disabled
    }

    pub(super) fn effect_service_operators(&self) -> impl Iterator<Item = &str> {
        self.effect_chain.service_operators.iter().map(String::as_str)
    }

    #[cfg(feature = "angular")]
    pub(super) fn written_role(&self, name: &str) -> Option<Role> {
        self.definitions.get(name).map(|definition| definition.role)
    }

    #[cfg(feature = "angular")]
    pub(super) fn effect_option(&self, factory: &str, name: &str) -> Option<EffectOption> {
        self.definitions.get(factory)?.effect_options.as_ref()?.get(name).copied()
    }

    pub(super) fn effect_error_patterns(&self) -> (&str, &str) {
        (&self.effect_chain.error_operator, &self.effect_chain.error_wrapper)
    }

    pub(super) fn feature_name_property(&self) -> &str {
        &self.feature_name_property
    }
}

fn dispatch_option(options: &BTreeMap<String, EffectOption>) -> Option<&str> {
    if !options.keys().all(|name| super::extract::typescript_identifier(name)) {
        return None;
    }
    crate::semantic_intelligence::select_unique(options.iter().filter_map(|(name, option)| {
        (*option == EffectOption::DispatchEnabled).then_some(name.as_str())
    })).ok()
}

pub(super) fn detects(source: &str) -> bool {
    profile().detects(source)
}

pub(super) fn store_receiver() -> &'static str {
    profile().store_receiver()
}

pub(super) fn dispatch_method() -> &'static str {
    profile().dispatch_method()
}

pub(super) fn selector_operator() -> &'static str {
    profile().selector_operator()
}

pub(super) fn written_identity(role: Role) -> &'static str {
    &profile().written[&role].0
}
