use crate::layers::meta::semantic::SemanticRelation;
use std::{collections::BTreeSet, sync::OnceLock};

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::angular_meta) struct Fields {
    pub(in crate::angular_meta) path: &'static str,
    pub(in crate::angular_meta) providers: &'static str,
    pub(in crate::angular_meta) children: &'static str,
    pub(in crate::angular_meta) component: &'static str,
    pub(in crate::angular_meta) lazy_component: &'static str,
    pub(in crate::angular_meta) lazy_children: &'static str,
    pub(in crate::angular_meta) resolve: &'static str,
    pub(in crate::angular_meta) component_relation: SemanticRelation,
    pub(in crate::angular_meta) children_relation: SemanticRelation,
    pub(in crate::angular_meta) resolver_relation: SemanticRelation,
    pub(in crate::angular_meta) router_package: &'static str,
    pub(in crate::angular_meta) routes_type: &'static str,
    pub(in crate::angular_meta) provide_router: &'static str,
    #[cfg(feature = "typescript")]
    pub(in crate::angular_meta) route_argument: usize,
    #[cfg(not(feature = "typescript"))]
    #[serde(rename = "route_argument")]
    _route_argument: usize,
    pub(in crate::angular_meta) router_module: &'static str,
    root_method: &'static str,
    child_method: &'static str,
    pub(super) written_guard_prefix: &'static str,
    pub(super) written_guard_function: &'static str,
    pub(super) written_resolver_interface: &'static str,
    pub(super) written_resolver_function: &'static str,
}

pub(in crate::angular_meta) fn fields() -> &'static Fields {
    static FIELDS: OnceLock<Fields> = OnceLock::new();
    FIELDS.get_or_init(|| {
        let fields: Fields = serde_json::from_str(include_str!("field-reference.json"))
            .expect("valid embedded Angular route fields");
        let names = [
            fields.path, fields.providers, fields.children, fields.component,
            fields.lazy_component, fields.lazy_children, fields.resolve,
            fields.router_package, fields.routes_type, fields.provide_router,
            fields.router_module, fields.root_method, fields.child_method,
            fields.written_guard_prefix, fields.written_guard_function,
            fields.written_resolver_interface, fields.written_resolver_function,
        ];
        let mut distinct = BTreeSet::new();
        assert!(names.into_iter().all(|name| !name.is_empty() && distinct.insert(name)));
        assert_eq!(
            (fields.component_relation, fields.children_relation, fields.resolver_relation),
            (SemanticRelation::RouteMapsTo, SemanticRelation::LoadsChildren, SemanticRelation::ResolvedBy),
            "route operands must project their existing endpoint contracts",
        );
        fields
    })
}

pub(super) fn nominates_root(text: &str) -> bool {
    static PREFIXES: OnceLock<[String; 2]> = OnceLock::new();
    let fields = fields();
    let prefixes = PREFIXES.get_or_init(|| {
        [fields.root_method, fields.child_method]
            .map(|method| format!("{}.{method}", fields.router_module))
    });
    text.contains(fields.routes_type) || prefixes.iter().any(|prefix| text.contains(prefix.as_str()))
}

#[cfg(feature = "angular")]
pub(in crate::angular_meta) fn is_registration_method(name: &str) -> bool {
    let fields = fields();
    name == fields.root_method || name == fields.child_method
}

#[cfg(feature = "typescript")]
pub(super) use crate::angular_meta::route_objects::guard_profile::written_field as guard_field;

#[cfg(not(feature = "typescript"))]
pub(super) fn guard_field(id: &str) -> &'static str {
    #[derive(serde::Deserialize)]
    struct Rule {
        id: &'static str,
        claim: &'static str,
    }
    #[derive(serde::Deserialize)]
    struct Reference {
        rules: Vec<Rule>,
    }
    static REFERENCE: OnceLock<Reference> = OnceLock::new();
    REFERENCE
        .get_or_init(|| {
            serde_json::from_str(include_str!("../route-guard-reference.json"))
                .expect("valid embedded written guard fields")
        })
        .rules
        .iter()
        .find(|rule| rule.id == id)
        .expect("required embedded written guard field")
        .claim
}
