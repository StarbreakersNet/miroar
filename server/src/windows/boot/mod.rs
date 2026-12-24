//! The host started with Windows, before any sign-in: the `MiroarHost` service runs as the system
//! and keeps the host (the app's "agent", without a window) running in the session shown on the
//! screen, as the system too, so that it captures the sign-in screen and the secure desktop. The
//! app's window then only drives that agent. Turning it on or off needs administrator rights once.

mod acl;
mod elevate;
mod install;
mod service;

pub use acl::share_with_users;
pub use elevate::{ElevationError, run_elevated};
pub use install::{install, installed_exe, is_installed, prepare_machine_dir, remove, uninstall};
pub use service::{run as run_service, wait_for_stop};

pub const SERVICE_NAME: &str = "MiroarHost";
