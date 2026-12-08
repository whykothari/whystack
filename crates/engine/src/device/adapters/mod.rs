pub mod claude;
pub mod codex;

use super::*;

pub trait DeviceAdapter: Sync {
    fn id(&self) -> &'static str;

    fn settings(&self, home: &Path) -> PathBuf;

    fn owned_keys(&self) -> &'static [&'static [&'static str]];

    fn union_keys(&self) -> &'static [&'static [&'static str]] {
        &[]
    }

    fn install_plugin(&self, ctx: &mut Ctx, top: &str) -> Result<(), String>;
}

static ALL: [&dyn DeviceAdapter; 2] = [&claude::Claude, &codex::Codex];

pub fn all() -> &'static [&'static dyn DeviceAdapter] {
    &ALL
}
