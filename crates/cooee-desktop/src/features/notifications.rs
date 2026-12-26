#[cfg(target_os = "macos")]
mod calls;
#[cfg(target_os = "macos")]
mod page;
pub(crate) mod state;

#[cfg(target_os = "macos")]
pub(crate) use calls::Notifications;
#[cfg(target_os = "macos")]
pub(crate) use page::PAGE;
