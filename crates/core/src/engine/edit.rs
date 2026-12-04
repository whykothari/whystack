use super::*;

#[derive(Clone, Debug)]
pub struct FileEdit {
    pub path: PathBuf,
    pub text: Option<String>,
    pub mode: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Edit {
    pub project: String,
    pub note: String,
    pub files: Vec<FileEdit>,
    pub prune: Vec<PathBuf>,
}

impl Edit {
    pub fn computer(note: &str) -> Edit {
        Edit { note: note.to_string(), ..Edit::default() }
    }

    pub fn project(dir: &Path, note: &str) -> Edit {
        Edit { project: dir.display().to_string(), note: note.to_string(), ..Edit::default() }
    }

    pub fn write(mut self, path: &Path, text: &str, mode: u32) -> Edit {
        self.files.push(FileEdit { path: path.to_path_buf(), text: Some(text.to_string()), mode });
        self
    }

    pub fn remove(mut self, path: &Path, stop: &Path) -> Edit {
        self.files.push(FileEdit { path: path.to_path_buf(), text: None, mode: 0o644 });
        let mut dir = path.parent();
        while let Some(folder) = dir.filter(|d| *d != stop && d.starts_with(stop)) {
            self.prune.push(folder.to_path_buf());
            dir = folder.parent();
        }
        self
    }
}

pub fn run(ctx: &mut Ctx, edit: &Edit) -> Result<(), String> {
    ctx.project = edit.project.clone();
    for file in &edit.files {
        match &file.text {
            Some(text) => ctx.view.write_mode(&file.path, text, file.mode)?,
            None => ctx.view.remove(&file.path)?,
        }
        ctx.log_change(&file.path, "none", &edit.note);
    }
    for dir in &edit.prune {
        ctx.view.rmdir(dir);
    }
    Ok(())
}

pub fn save(edit: Edit) -> Result<(), String> {
    let outcome = apply(&Job::Edit(edit), None);
    if outcome.ok {
        return Ok(());
    }
    let said = outcome.out.iter().rev().find_map(|line| match line {
        Line::Say(text) => Some(text.clone()),
        Line::Raw(_) => None,
    });
    Err(said.unwrap_or_else(|| "whystack could not save the change".to_string()))
}
