//! The command lines of the host started with Windows, written by the installation and the
//! service, read by the app: `miroar.exe --service`, which runs `miroar.exe --agent`.

pub const SERVICE_ARG: &str = "--service";
pub const AGENT_ARG: &str = "--agent";

/// Exit code of an agent that installed an update. The service then stops with an error, which
/// Windows answers by starting it again: from the new executable, like the agent.
pub const AGENT_UPDATED: u32 = 75;
