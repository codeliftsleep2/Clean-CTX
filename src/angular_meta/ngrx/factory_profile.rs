use std::{collections::BTreeMap, sync::OnceLock};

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
struct Definition<'a> {
    name: &'a str,
    module: Option<&'a str>,
    role: Role,
    written: Option<Written>,
    registration: Option<Registration>,
    #[serde(default)]
    detect_call: bool,
    #[serde(borrow)]
    entity_options: Option<EntityOptions<'a>>,
    #[serde(borrow)]
    effect_options: Option<BTreeMap<&'a str, EffectOption>>,
    discriminant: Option<&'a str>,
    feature_name_property: Option<&'a str>,
}

pub(super) struct LegacyAction {
    pub(super) interface: &'static str,
    pub(super) module: &'static str,
    pub(super) discriminant: &'static str,
}

#[derive(Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum EffectOption {
    DispatchEnabled,
    Boolean,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct EntityOptions<'a> {
    pub(super) select_id: &'a str,
    pub(super) sort_comparer: &'a str,
    #[serde(borrow)]
    pub(super) selectors: Vec<&'a str>,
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

struct Profile {
    definitions: BTreeMap<&'static str, Definition<'static>>,
    written: BTreeMap<Role, (&'static str, String)>,
    store_registration: &'static str,
    store_receiver: &'static str,
    store_annotation: String,
    dispatch_method: &'static str,
    selector_operator: &'static str,
    store_sites: [String; 6],
    detection: Vec<String>,
    entity_adapter: &'static str,
    written_dispatch_disabled: String,
    feature_name_property: String,
    legacy_action: LegacyAction,
}

fn profile() -> &'static Profile {
    static PROFILE: OnceLock<Profile> = OnceLock::new();
    PROFILE.get_or_init(|| {
        let rows = crate::semantic_intelligence::compile_reference(
            include_str!("factory-reference.json"),
            |definition: Definition<'static>| {
                (definition.module.is_none_or(|module| !module.is_empty())
                    && (definition.role == Role::EffectOutputTransform)
                        == definition.module.is_none()
                    && (definition.role == Role::RegistrationMethod)
                        == definition.registration.is_some()
                    && (definition.role == Role::EntityAdapter)
                        == definition.entity_options.is_some()
                    && (definition.role == Role::Effect) == definition.effect_options.is_some()
                    && (definition.role == Role::LegacyAction)
                        == definition.discriminant.is_some()
                    && definition.discriminant.is_none_or(|member| !member.is_empty())
                    && (definition.role == Role::Feature)
                        == definition.feature_name_property.is_some()
                    && definition.feature_name_property.is_none_or(|name| !name.is_empty()))
                .then_some((definition.name, definition))
            },
        )
        .expect("valid NgRx factory definitions");
        let unique_identity = |role| {
            let mut names = rows
                .iter()
                .filter_map(|(name, definition)| (definition.role == role).then_some(*name));
            let name = names.next().expect("required NgRx Store identity");
            assert!(names.next().is_none(), "unique NgRx Store identity");
            name
        };
        let store_registration = unique_identity(Role::StoreRegistration);
        let store_receiver = unique_identity(Role::StoreReceiver);
        let dispatch_method = unique_identity(Role::DispatchMethod);
        let selector_operator = unique_identity(Role::SelectorOperator);
        let pipe = super::super::rx::reference::pipe();
        let mut written = BTreeMap::new();
        let mut detection = Vec::new();
        let mut packages = std::collections::BTreeSet::new();
        for (name, definition) in &rows {
            if let Some(module) = definition.module {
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
            assert!(
                written.insert(definition.role, (*name, pattern)).is_none(),
                "unique written factory per role"
            );
        }
        for package in packages {
            detection.extend([format!("from '{package}'"), format!("from \"{package}\"")]);
        }
        let entity_adapter = unique_identity(Role::EntityAdapter);
        let feature_name_property = rows
            .iter()
            .find_map(|(_, definition)| definition.feature_name_property)
            .expect("required NgRx feature name property");
        let legacy_interface = unique_identity(Role::LegacyAction);
        let legacy_definition = rows
            .iter()
            .find_map(|(name, definition)| (*name == legacy_interface).then_some(definition))
            .expect("required NgRx legacy action");
        let legacy_action = LegacyAction {
            interface: legacy_interface,
            module: legacy_definition.module.expect("required NgRx Action package"),
            discriminant: legacy_definition.discriminant.expect("required action discriminant"),
        };
        let written_effect = written[&Role::Effect].0;
        let mut dispatch_options = rows
            .iter()
            .find(|(name, _)| *name == written_effect)
            .and_then(|(_, definition)| definition.effect_options.as_ref())
            .expect("required NgRx effect options")
            .iter()
            .filter_map(|(name, option)| (*option == EffectOption::DispatchEnabled).then_some(*name));
        let dispatch_option = dispatch_options.next().expect("required effect dispatch option");
        assert!(dispatch_options.next().is_none(), "unique effect dispatch option");
        Profile {
            store_registration,
            store_receiver,
            store_annotation: format!(": {store_receiver}<"),
            dispatch_method,
            selector_operator,
            store_sites: [
                format!("this.store.{dispatch_method}("),
                format!("store.{dispatch_method}("),
                format!("this.store.{selector_operator}("),
                format!("store.{selector_operator}("),
                format!("this.store.{pipe}({selector_operator}("),
                format!("store.{pipe}({selector_operator}("),
            ],
            definitions: rows.into_iter().collect(),
            written,
            detection,
            entity_adapter,
            written_dispatch_disabled: format!("{dispatch_option}: false"),
            feature_name_property: format!("{feature_name_property}:"),
            legacy_action,
        }
    })
}

pub(super) fn legacy_action() -> &'static LegacyAction {
    &profile().legacy_action
}

pub(super) fn detects(source: &str) -> bool {
    profile().detection.iter().any(|pattern| source.contains(pattern))
}

pub(super) fn entity_options() -> &'static EntityOptions<'static> {
    let profile = profile();
    profile.definitions[profile.entity_adapter]
        .entity_options
        .as_ref()
        .expect("required NgRx entity options")
}

pub(super) fn matches(module: &str, name: &str, role: Role) -> bool {
    profile().definitions.get(name).is_some_and(|definition| {
        definition.role == role
            && match definition.module {
                Some(expected) => expected == module,
                None => super::super::rx::packages::operator_package(module),
            }
    })
}

pub(super) fn store_registration() -> &'static str {
    profile().store_registration
}

pub(super) fn registration(name: &str) -> Option<Registration> {
    profile().definitions.get(name)?.registration
}

pub(super) fn store_receiver() -> &'static str {
    profile().store_receiver
}

pub(super) fn store_annotation() -> &'static str {
    &profile().store_annotation
}

pub(super) fn store_sites() -> &'static [String; 6] {
    &profile().store_sites
}

pub(super) fn dispatch_method() -> &'static str {
    profile().dispatch_method
}

pub(super) fn selector_operator() -> &'static str {
    profile().selector_operator
}

#[cfg(feature = "angular")]
pub(super) fn written_role(name: &str) -> Option<Role> {
    profile()
        .definitions
        .get(name)
        .map(|definition| definition.role)
}

pub(super) fn written_pattern(role: Role) -> &'static str {
    &profile().written[&role].1
}

pub(super) fn written_identity(role: Role) -> &'static str {
    profile().written[&role].0
}

pub(super) fn written_dispatch_disabled() -> &'static str {
    &profile().written_dispatch_disabled
}

pub(super) fn feature_name_property() -> &'static str {
    &profile().feature_name_property
}

#[cfg(feature = "angular")]
pub(super) fn effect_option(factory: &str, name: &str) -> Option<EffectOption> {
    profile()
        .definitions
        .get(factory)?
        .effect_options
        .as_ref()?
        .get(name)
        .copied()
}
