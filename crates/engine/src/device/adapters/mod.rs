pub mod claude;
pub mod codex;
pub mod hooks;
pub(crate) mod links;
pub(crate) mod skill_lists;
#[cfg(test)]
mod tests;

use super::*;
use crate::utils::list_text;

pub trait DeviceAdapter: Sync {
    fn id(&self) -> &'static str;

    fn settings(&self, home: &Path) -> PathBuf;

    fn owned_keys(&self) -> &'static [&'static [&'static str]] {
        &[]
    }

    fn own_plugin(&self) -> (&'static str, &'static str);

    fn install_plugin(&self, ctx: &mut Ctx, bin: &str, top: &str) -> Result<(), String>;
}

static ALL: [&dyn DeviceAdapter; 2] = [&claude::Claude, &codex::Codex];

pub fn all() -> &'static [&'static dyn DeviceAdapter] {
    &ALL
}
