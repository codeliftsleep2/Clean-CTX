//! Canonical Angular injection export identity for written and native consumers.
use std::sync::OnceLock;

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Identity {
    pub(super) module: &'static str,
    pub(super) name: &'static str,
}

pub(super) fn identity() -> &'static Identity {
    static IDENTITY: OnceLock<Identity> = OnceLock::new();
    IDENTITY.get_or_init(|| {
        let identity: Identity = serde_json::from_str(include_str!("inject-reference.json"))
            .expect("valid Angular injection identity");
        assert!(!identity.module.is_empty() && !identity.name.is_empty());
        identity
    })
}
