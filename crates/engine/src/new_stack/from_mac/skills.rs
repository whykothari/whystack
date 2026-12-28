use super::secrets::holds_secret;
use super::{Built, Left, Move, Want, same_place};
use crate::device::adapters::{all, links::EXTRA_SKILLS};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use whystack_base::file_hash::sha256;
use whystack_projects::files::looks_secret;
use whystack_providers::agents::acts;
use whystack_stack::find_stack::short;
use whystack_stack::registry::SKILLS;
use whystack_stack::text_checks::frontmatter;

pub const SHARED: &str = ".agents/skills";
const MAX_FILES: usize = 2000;

pub struct Folder {
    files: Vec<(PathBuf, PathBuf)>,
    hash: String,
}

fn walk(top: &Path, real: &Path, at: &Path, rel: &Path, out: &mut Vec<(PathBuf, PathBuf)>) -> Result<(), String> {
    let mut entries: Vec<PathBuf> =
        fs::read_dir(at).map_err(|e| format!("It cannot be read: {e}."))?.flatten().map(|e| e.path()).collect();
    entries.sort();
    for path in entries {
        let name = path.file_name().unwrap_or_default().to_os_string();
        let text = name.to_string_lossy();
        if text == ".git" || text == ".DS_Store" {
            continue;
        }
        if looks_secret(&text) {
            return Err(format!("Its file {} looks like a secret.", rel.join(&name).display()));
        }
        let found = fs::canonicalize(&path).map_err(|_| "It has a broken link.".to_string())?;
        if !found.starts_with(real) {
            return Err("It has a link to a file outside its folder.".into());
        }
        if (path.is_symlink() && top == found) || rel.components().count() > 12 {
            return Err("It has a link to its own folder.".into());
        }
        if out.len() >= MAX_FILES {
            return Err(format!("It has more than {MAX_FILES} files."));
        }
        if found.is_dir() {
            walk(top, real, &path, &rel.join(&name), out)?;
        } else {
            out.push((rel.join(&name), found));
        }
    }
    Ok(())
}

fn without_name(text: &str) -> String {
    let mut inside = false;
    let keep = |(i, line): &(usize, &str)| {
        let edge = line.trim_end() == "---";
        inside = if *i == 0 { edge } else { inside && !edge };
        !(inside && line.starts_with("name:"))
    };
    text.split_inclusive('\n').enumerate().filter(keep).map(|(_, line)| line).collect()
}

fn with_name(text: &str, name: &str) -> String {
    let old = frontmatter(text, "name");
    if old.trim_matches(['"', '\'', ' ']) == name || !text.starts_with("---\n") {
        return text.to_string();
    }
    format!("---\nname: {name}\n{}", without_name(text).strip_prefix("---\n").unwrap_or_default())
}

pub fn read(dir: &Path) -> Result<Folder, String> {
    use std::os::unix::fs::PermissionsExt;
    let real = fs::canonicalize(dir).map_err(|_| "It is a broken link.".to_string())?;
    let mut files = Vec::new();
    walk(&real, &real, &real, Path::new(""), &mut files)?;
    let mut all = String::new();
    for (rel, path) in &files {
        let bytes = fs::read(path).map_err(|e| format!("It cannot be read: {e}."))?;
        let text = String::from_utf8(bytes);
        if text.as_ref().is_ok_and(|t| holds_secret(t)) {
            return Err(format!("Its file {} holds a secret.", rel.display()));
        }
        let sum = match text {
            Ok(t) if rel == Path::new("SKILL.md") => sha256(without_name(&t).as_bytes()),
            Ok(t) => sha256(t.as_bytes()),
            Err(e) => sha256(e.as_bytes()),
        };
        let exec = fs::metadata(path).is_ok_and(|m| m.permissions().mode() & 0o111 != 0);
        all.push_str(&format!("{} {exec} {sum}\n", rel.display()));
    }
    Ok(Folder { files, hash: sha256(all.as_bytes()) })
}

impl Folder {
    pub fn same(&self, other: &Folder) -> bool {
        self.hash == other.hash
    }

    pub fn copy_to(&self, dir: &Path, name: &str) -> Result<(), String> {
        for (rel, from) in &self.files {
            let to = dir.join(rel);
            fs::create_dir_all(to.parent().unwrap_or(dir)).map_err(|e| e.to_string())?;
            fs::copy(from, &to).map_err(|e| format!("cannot copy {}: {e}", short(from)))?;
        }
        let file = dir.join("SKILL.md");
        let text = fs::read_to_string(&file).map_err(|e| format!("cannot read the skill {name}: {e}"))?;
        let named = with_name(&text, name);
        if named != text {
            fs::write(&file, named).map_err(|e| format!("cannot write the skill {name}: {e}"))?;
        }
        Ok(())
    }
}

pub fn slug(name: &str) -> String {
    let text: String =
        name.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' }).collect();
    let text = text.trim_matches('-');
    if text.is_empty() { "item".into() } else { text[..text.len().min(50)].trim_end_matches('-').to_string() }
}

pub fn free_name(base: &str, suffix: &str, taken: impl Fn(&str) -> bool) -> String {
    let suffixed = format!("{base}-{}", slug(suffix));
    let numbered = (2..).map(|n| format!("{suffixed}-{n}"));
    [base.to_string(), suffixed.clone()].into_iter().chain(numbered).find(|n| !taken(n)).unwrap_or(suffixed)
}

pub fn folders(root: &Path) -> Vec<(String, PathBuf)> {
    let mut found: Vec<(String, PathBuf)> = fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
        .filter(|(name, path)| !name.starts_with('.') && name != "synced" && path.join("SKILL.md").is_file())
        .collect();
    found.sort();
    found
}

type Root = (&'static str, String, Vec<&'static str>);

fn roots(want: &Want) -> Vec<Root> {
    let on = |id: &str| want.agents.iter().any(|a| a == id);
    let off: Vec<PathBuf> = all()
        .iter()
        .filter(|a| !on(a.id()))
        .filter_map(|a| a.settings(&want.home).parent().map(Path::to_path_buf))
        .collect();
    let is_off = |root: &str| off.iter().any(|o| want.home.join(root).starts_with(o));
    let mut out: Vec<Root> = Vec::new();
    for id in &want.agents {
        let list = acts(id).home_setup().skills.unwrap_or_default();
        let linked: Vec<_> = [SHARED, EXTRA_SKILLS].into_iter().filter(|r| list.contains(r) && !is_off(r)).collect();
        for root in list.iter().filter(|r| !r.contains("/.") && !is_off(r)) {
            if !out.iter().any(|(r, ..)| r == root) {
                let linked = if [SHARED, EXTRA_SKILLS].contains(root) { vec![*root] } else { linked.clone() };
                out.push((root, id.clone(), linked));
            }
        }
    }
    out.sort_by_key(|(root, ..)| [SHARED, EXTRA_SKILLS].iter().position(|r| r == root).unwrap_or(2));
    out
}

pub fn in_stack(path: &Path) -> bool {
    let Ok(real) = fs::canonicalize(path) else { return false };
    real.ancestors().skip(1).any(|dir| dir.join("roles").is_dir() && dir.join("agents/stack.toml").is_file())
}

pub fn add(built: &mut Built, want: &Want) -> Result<Vec<String>, String> {
    let mut kept: BTreeMap<String, Folder> = BTreeMap::new();
    let mut seen = Vec::new();
    let mut places = Vec::new();
    for (root, agent, linked) in roots(want) {
        let dir = want.home.join(root);
        let Ok(real) = fs::canonicalize(&dir) else { continue };
        if seen.contains(&real) {
            continue;
        }
        seen.push(real);
        for (old, path) in folders(&dir).into_iter().filter(|(_, path)| !in_stack(path)) {
            let folder = match read(&path) {
                Ok(folder) => folder,
                Err(why) => {
                    built.left.push(Left::new(&old, "skill", &why));
                    continue;
                }
            };
            let base = slug(&old);
            let same = kept.iter().find(|(name, f)| name.starts_with(&base) && f.same(&folder)).map(|(n, _)| n.clone());
            let name = match same {
                Some(name) => name,
                None => {
                    let name = free_name(&base, &agent, |n| kept.contains_key(n));
                    folder.copy_to(&built.stack.join(SKILLS).join(&name), &name)?;
                    kept.insert(name.clone(), folder);
                    name
                }
            };
            built.items.add("skills", &name, &short(&path), (old != name).then_some(old.as_str()));
            let standard = [SHARED, EXTRA_SKILLS].contains(&root);
            built.moves.push(Move {
                from: path.clone(),
                skill: name.clone(),
                relink: !standard || old != name,
                keep: false,
            });
            places.push(linked.iter().map(|r| want.home.join(r).join(&name)).collect::<Vec<_>>());
            built.row(&path, "move", &format!("{SKILLS}/{name}"));
        }
    }
    let from: Vec<PathBuf> = built.moves.iter().map(|m| m.from.clone()).collect();
    let free = |place: &PathBuf| fs::symlink_metadata(place).is_err() || from.iter().any(|f| same_place(f, place));
    for (one, places) in built.moves.iter_mut().zip(&places) {
        one.keep = !places.iter().any(free);
    }
    Ok(kept.into_keys().collect())
}
