//! Request-thread-owned deterministic worker injection, absent in product builds.
use std::{cell::RefCell, path::Path, sync::Arc};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Event {
    Started,
    Captured,
    Finished,
}
pub(crate) type Hook = Arc<dyn Fn(Event, &Path) + Send + Sync>;
thread_local! {static HOOK:RefCell<Option<Hook>>=const{RefCell::new(None)};}
pub(crate) struct Scope(Option<Hook>);
pub(crate) fn enter(hook: Option<Hook>) -> Scope {
    Scope(HOOK.with(|h| h.replace(hook)))
}
pub(crate) fn context() -> Option<Hook> {
    HOOK.with(|h| h.borrow().clone())
}
pub(crate) fn event(event: Event, path: &Path) {
    if let Some(hook) = context() {
        hook(event, path);
    }
}
impl Drop for Scope {
    fn drop(&mut self) {
        HOOK.with(|h| h.replace(self.0.take()));
    }
}
