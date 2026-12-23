//! The Microsoft Store delivers updates for this build. The window still opens,
//! and a check reports that this copy does not update itself.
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
        Err(Message::new("error.updates-store"))
    }

    pub fn automatically_checks(&self) -> Option<bool> {
        None
    }

    pub fn set_automatically_checks(&self, _enabled: bool) -> Result<(), Message> {
        Err(Message::new("error.updates-store"))
    }

    pub fn take_relaunch(&self) -> Option<RelaunchContinuation> {
        None
    }

    pub fn postpone(&self, _continuation: RelaunchContinuation) {}
}
