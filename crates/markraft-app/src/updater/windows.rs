//! Windows builds do not ship an updater yet. The window still opens, and a
//! check reports that updates are unavailable.
use crate::locale::Message;
use markraft_workspace::standalone::updater::RelaunchContinuation;

pub struct Updater;

impl Updater {
    pub fn new() -> Self {
        Self
    }

    pub fn take_startup_error(&mut self) -> Option<Message> {
        None
    }

    pub fn check(&self) -> Result<(), Message> {
        Err(Message::new("error.updates-unbundled"))
    }

    pub fn automatically_checks(&self) -> Option<bool> {
        None
    }

    pub fn set_automatically_checks(&self, _enabled: bool) -> Result<(), Message> {
        Err(Message::new("error.updates-unbundled"))
    }

    pub fn take_relaunch(&self) -> Option<RelaunchContinuation> {
        None
    }

    pub fn postpone(&self, _continuation: RelaunchContinuation) {}
}
