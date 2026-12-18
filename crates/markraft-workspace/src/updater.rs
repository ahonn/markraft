use crate::locale::Message;
pub type RelaunchContinuation = Box<dyn FnOnce()>;
pub fn resume(continuation: RelaunchContinuation) {
    continuation();
}
pub trait UpdateServices {
    /// Whether this copy updates itself. A copy that a store updates, or that a
    /// host embeds, shows no update controls.
    fn updates_itself(&self) -> bool {
        false
    }
    fn take_startup_error(&mut self) -> Option<Message> {
        None
    }
    fn check(&self) -> Result<(), Message> {
        Err(Message::new("error.updates-unconfigured"))
    }
    fn automatically_checks(&self) -> Option<bool> {
        None
    }
    fn set_automatically_checks(&self, _: bool) -> Result<(), Message> {
        Ok(())
    }
    fn take_relaunch(&self) -> Option<RelaunchContinuation> {
        None
    }
    fn postpone(&self, _: RelaunchContinuation) {}
    /// The store page that takes a review of this copy. `None` for a copy that
    /// no store distributes: it never asks for a rating.
    fn review_page(&self) -> Option<&'static str> {
        None
    }
    /// Ask the store to show its request for a rating. The store decides
    /// whether it shows one, and how often.
    fn request_rating(&self) {}
}
pub struct Disabled;
impl UpdateServices for Disabled {}
pub type Updater = Box<dyn UpdateServices>;
