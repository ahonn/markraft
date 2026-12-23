//! Distribution-specific updates; store builds never link an updater.
#[cfg(all(feature = "mac-app-store", feature = "direct-distribution"))]
compile_error!(
    "mac-app-store requires --no-default-features; Sparkle cannot ship in the store build"
);
#[cfg(all(feature = "microsoft-store", feature = "direct-distribution"))]
compile_error!(
    "microsoft-store requires --no-default-features; a store build cannot also update itself"
);
#[cfg(all(feature = "microsoft-store", feature = "mac-app-store"))]
compile_error!("select one store channel: mac-app-store or microsoft-store");
#[cfg(all(feature = "microsoft-store", not(windows)))]
compile_error!("microsoft-store builds only on Windows");

#[cfg(not(any(
    feature = "mac-app-store",
    feature = "microsoft-store",
    feature = "direct-distribution"
)))]
compile_error!(
    "select a distribution channel: direct-distribution, mac-app-store, or microsoft-store"
);

#[cfg(all(feature = "direct-distribution", target_os = "macos"))]
mod direct;
#[cfg(all(feature = "direct-distribution", target_os = "macos"))]
pub use direct::Updater;

#[cfg(all(feature = "direct-distribution", not(target_os = "macos")))]
#[path = "updater/windows.rs"]
mod windows;
#[cfg(all(feature = "direct-distribution", not(target_os = "macos")))]
pub use windows::Updater;

#[cfg(feature = "mac-app-store")]
mod store;
#[cfg(feature = "mac-app-store")]
pub use store::{REVIEW_PAGE, Updater};

#[cfg(feature = "microsoft-store")]
#[path = "updater/store_windows.rs"]
mod store_windows;
#[cfg(feature = "microsoft-store")]
pub use store_windows::Updater;
