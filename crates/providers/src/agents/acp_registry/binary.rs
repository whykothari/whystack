use super::*;
use crate::agents::saved_status::save_bytes;
use crate::updates::{run_job, tail};
use std::fs::{self, create_dir, create_dir_all, remove_dir_all, rename};
use std::io;
use std::os::unix::fs::{PermissionsExt, symlink};
use whystack_base::{file_hash, run_program::Spec, web_request};

pub(super) struct Temp(pub PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = remove_dir_all(&self.0);
    }
}

pub(super) fn download(home: &Path, agent: &Value, job: &str) -> Result<PathBuf, String> {
    let id = agent["id"].as_str().filter(|s| valid_id(s)).ok_or("invalid ACP id")?;
    let bin = Binary::read(&agent["binary"]).ok_or("invalid ACP binary")?;
    let bytes = web_request::get_bytes(bin.url, 512 * 1024 * 1024, Duration::from_secs(300))
        .map_err(|e| format!("cannot download {}: {e}", bin.url))?;
    install(home, id, &bin, job, &bytes).map_err(|e| format!("cannot install {id}: {e}"))
}

fn check_link(link: &Path, dest: &Path) -> io::Result<()> {
    match link.symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
        Ok(meta) if meta.is_symlink() => {
            if let (Ok(target), Ok(folder)) = (link.canonicalize(), dest.canonicalize())
                && target.starts_with(folder)
                && target.is_file()
            {
                return Ok(());
            }
            if !link.exists() && link.read_link()?.starts_with(dest) {
                return Ok(());
            }
        }
        _ => {}
    }
    Err(io::Error::other(format!("{} already exists outside this install", short(link))))
}

fn bundle(stage: &Path, cmd: &str, app: &str, home: &Path) -> io::Result<PathBuf> {
    let mut from = stage.to_path_buf();
    for part in cmd.split('/') {
        from.push(part);
        if part == app {
            break;
        }
    }
    if !from.is_dir() || !from.canonicalize()?.starts_with(stage.canonicalize()?) || from.is_symlink() {
        return Err(io::Error::other("the archive has no matching app"));
    }
    let apps = home.join("Applications");
    create_dir_all(&apps)?;
    let dest = apps.join(app);
    if dest.symlink_metadata().is_ok() {
        return Err(io::Error::other(format!("{} already exists", short(&dest))));
    }
    rename(from, &dest)?;
    Ok(dest)
}

fn publish(temp: &Path, stage: &Path, dest: &Path, cmd: &str, link: &Path) -> io::Result<()> {
    if dest.is_symlink() || (dest.try_exists()? && !dest.is_dir()) {
        return Err(io::Error::other(format!("cannot replace {}", short(dest))));
    }
    check_link(link, dest)?;
    let new_link = temp.join("link");
    symlink(dest.join(cmd), &new_link)?;
    let old = temp.join("previous");
    let replace = dest.try_exists()?;
    if replace {
        rename(dest, &old)?;
    }
    let result = rename(stage, dest).and_then(|_| rename(&new_link, link));
    if result.is_err() {
        if dest.try_exists()? {
            rename(dest, stage)?;
        }
        if replace {
            rename(old, dest)?;
        }
    }
    result
}

pub(super) fn install(home: &Path, id: &str, bin: &Binary, job: &str, bytes: &[u8]) -> io::Result<PathBuf> {
    if bytes.is_empty() {
        return Err(io::Error::other("empty download"));
    }
    if let Some(sum) = bin.sha
        && !file_hash::sha256(bytes).eq_ignore_ascii_case(sum)
    {
        return Err(io::Error::other("the SHA-256 sum does not match"));
    }
    let root = home.join(ROOT);
    create_dir_all(&root)?;
    let path = root.join(format!(".{id}-{}-{}", std::process::id(), crate::updates::now_ms()));
    create_dir(&path)?;
    let temp = Temp(path);
    let stage = temp.0.join("new");
    create_dir(&stage)?;
    let command = stage.join(bin.cmd);
    if bin.archive() {
        let archive = temp.0.join("download");
        save_bytes(&archive, bytes, Some(0o600)).map_err(io::Error::other)?;
        let mut spec = Spec::new("/usr/bin/tar");
        spec.arg("-xf").arg(&archive).arg("-C").arg(&stage);
        let (ok, text) = run_job(job, &mut spec).map_err(io::Error::other)?;
        if !ok {
            return Err(io::Error::other(format!("cannot unpack the archive: {}", tail(&text))));
        }
    } else {
        save_bytes(&command, bytes, Some(0o755)).map_err(io::Error::other)?;
    }
    if !command.canonicalize()?.starts_with(stage.canonicalize()?) {
        return Err(io::Error::other("the command points outside the archive"));
    }
    let app = bin.app();
    if app != Some(bin.name()) {
        if !command.is_file() || command.metadata()?.len() == 0 {
            return Err(io::Error::other("the archive has no matching command"));
        }
        fs::set_permissions(&command, fs::Permissions::from_mode(0o755))?;
    }
    if let Some(app) = app {
        return bundle(&stage, bin.cmd, app, home);
    }
    let dir = home.join(".local/bin");
    create_dir_all(&dir)?;
    let link = dir.join(bin.name());
    publish(&temp.0, &stage, &root.join(id), bin.cmd, &link)?;
    Ok(link)
}
