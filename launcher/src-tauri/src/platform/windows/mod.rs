pub(crate) mod lease;
pub(crate) mod instance;
pub(crate) mod shortcut;
mod desktop;
pub(crate) use desktop::{open, startup_error, webview_memory};
pub(crate) mod checks;
pub(crate) mod gpuprobe;
pub(crate) mod sensors;
mod launch;
mod pagefile;
mod paths;
mod profile;
pub(crate) use launch::*;
pub(crate) use profile::*;
mod hardware;
pub(crate) use hardware::detect;
pub(crate) use paths::*;

use crate::config::Config;
use anyhow::Result;
use std::path::Path;
pub(crate) fn ready(_: &Path) -> Result<()> {
    Ok(())
}
pub(crate) fn accept(_: &Path, _: bool) -> Result<Config> {
    anyhow::bail!("Linux settings import is unavailable")
}
pub(crate) fn dry_check(_: Config) -> Result<String> {
    anyhow::bail!("Linux setup is unavailable")
}
pub(crate) fn install_compiler(_: bool) -> Result<String> {
    anyhow::bail!("Linux compiler setup is unavailable")
}
pub(crate) fn host_facts(_: &Path, _: &Config, facts: super::Capabilities) -> super::Capabilities {
    facts
}
