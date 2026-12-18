use crate::locale::Message;

use markraft_workspace::standalone::updater::RelaunchContinuation;

/// The Mac App Store page of the app, opened to write a review.
pub const REVIEW_PAGE: &str = "macappstore://apps.apple.com/app/id6819551024?action=write-review";

// The class that asks for a rating is looked up by name at run time, so the
// framework that holds it is linked here by hand.
#[link(name = "StoreKit", kind = "framework")]
unsafe extern "C" {}

pub struct Updater;

impl Updater {
    pub fn new() -> Self {
        Self
    }

    pub fn take_startup_error(&mut self) -> Option<Message> {
        None
    }
    pub fn take_relaunch(&self) -> Option<RelaunchContinuation> {
        None
    }
    pub fn postpone(&self, continuation: RelaunchContinuation) {
        drop(continuation);
    }
    pub fn check(&self) -> Result<(), Message> {
        Err(Message::new("error.updates-unconfigured"))
    }
    /// Ask the App Store to show its request for a rating. The store shows it
    /// at most three times a year, and not at all to someone who turned such
    /// requests off. A system without the class is not asked.
    pub fn request_rating(&self) {
        use objc2::{msg_send, runtime::AnyClass};
        let Some(controller) = AnyClass::get(c"SKStoreReviewController") else {
            log::warn!("no SKStoreReviewController: the rating request was not shown");
            return;
        };
        let _: () = unsafe { msg_send![controller, requestReview] };
    }
}
