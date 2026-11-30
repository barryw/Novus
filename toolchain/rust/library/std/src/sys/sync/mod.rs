mod condvar;
mod futex;
#[cfg(target_os = "amigaos")]
pub(crate) use futex::{futex_wait, futex_wake_all};
mod mutex;
mod once;
mod once_box;
mod rwlock;
mod thread_parking;
#[cfg(any(all(target_vendor = "fortanix", target_env = "sgx"), test))]
#[cfg_attr(not(all(target_vendor = "fortanix", target_env = "sgx")), allow(dead_code))]
pub(crate) mod unsafe_list;

pub use condvar::Condvar;
pub use mutex::Mutex;
pub use once::{Once, OnceState};
#[allow(unused)] // Only used on some platforms.
use once_box::OnceBox;
pub use rwlock::RwLock;
pub use thread_parking::Parker;
