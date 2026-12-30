use std::borrow::Cow;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::UNIX_EPOCH;
use whystack_stack::{repo, roles::key_list};

pub static WATCH: OnceLock<bool> = OnceLock::new();
const HOSTED_BRANCH: &str = "main";

macro_rules! page {
    ($path:literal, $file:literal) => {
        ($path, $file, include_str!(concat!("../web/", $file)))
    };
}

pub const PAGES: [(&str, &str, &str); 107] = [
    page!("/", "index.html"),
    page!("/agentsetup.js", "agentsetup.js"),
    page!("/openin.js", "openin.js"),
    page!("/agentlook.css", "agentlook.css"),
    page!("/agentlook.js", "agentlook.js"),
    page!("/app.css", "app.css"),
    page!("/app.js", "app.js"),
    page!("/auth.js", "auth.js"),
    page!("/check.js", "check.js"),
    page!("/codearea.js", "codearea.js"),
    page!("/devices.css", "devices.css"),
    page!("/devices.js", "devices.js"),
    page!("/deviceagents.js", "deviceagents.js"),
    page!("/deviceitems.js", "deviceitems.js"),
    page!("/deviceneeds.js", "deviceneeds.js"),
    page!("/devicesplit.js", "devicesplit.js"),
    page!("/tips.js", "tips.js"),
    page!("/deviceitem.js", "deviceitem.js"),
    page!("/devicetabs.js", "devicetabs.js"),
    page!("/dom.js", "dom.js"),
    page!("/edit.js", "edit.js"),
    page!("/editor.css", "editor.css"),
    page!("/explorer.js", "explorer.js"),
    page!("/fileframe.js", "fileframe.js"),
    page!("/folderpicker.js", "folderpicker.js"),
    page!("/footpop.js", "footpop.js"),
    page!("/forms.js", "forms.js"),
    page!("/highlight.js", "highlight.js"),
    page!("/home.css", "home.css"),
    page!("/home.js", "home.js"),
    page!("/homeweek.js", "homeweek.js"),
    page!("/hosted.js", "hosted.js"),
    page!("/mcpsection.js", "mcpsection.js"),
    page!("/md.js", "md.js"),
    page!("/mode.js", "mode.js"),
    page!("/model.js", "model.js"),
    page!("/modes.js", "modes.js"),
    page!("/navorder.js", "navorder.js"),
    page!("/notices.js", "notices.js"),
    page!("/palette.js", "palette.js"),
    page!("/pickduplicates.js", "pickduplicates.js"),
    page!("/pickfolds.js", "pickfolds.js"),
    page!("/pickmode.js", "pickmode.js"),
    page!("/pickparts.js", "pickparts.js"),
    page!("/hooks.css", "hooks.css"),
    page!("/hooks.js", "hooks.js"),
    page!("/hookdetail.js", "hookdetail.js"),
    page!("/hookedit.js", "hookedit.js"),
    page!("/plugins.css", "plugins.css"),
    page!("/plugins.js", "plugins.js"),
    page!("/projects.js", "projects.js"),
    page!("/projectskills.js", "projectskills.js"),
    page!("/projectadd.js", "projectadd.js"),
    page!("/projectagents.js", "projectagents.js"),
    page!("/projectplugins.js", "projectplugins.js"),
    page!("/projectfacts.js", "projectfacts.js"),
    page!("/projectmode.js", "projectmode.js"),
    page!("/projectskilllist.js", "projectskilllist.js"),
    page!("/providers.js", "providers.js"),
    page!("/providers.css", "providers.css"),
    page!("/providerdetail.js", "providerdetail.js"),
    page!("/providerfeatures.js", "providerfeatures.js"),
    page!("/provideradd.js", "provideradd.js"),
    page!("/logo.js", "logo.js"),
    page!("/marketitem.js", "marketitem.js"),
    page!("/marks.js", "marks.js"),
    page!("/marketplace.js", "marketplace.js"),
    page!("/marketreg.js", "marketreg.js"),
    page!("/registries.js", "registries.js"),
    page!("/resize.js", "resize.js"),
    page!("/restore.js", "restore.js"),
    page!("/rolefiles.js", "rolefiles.js"),
    page!("/rolelists.js", "rolelists.js"),
    page!("/roles.css", "roles.css"),
    page!("/roles.js", "roles.js"),
    page!("/roletable.js", "roletable.js"),
    page!("/search.js", "search.js"),
    page!("/serveradd.js", "serveradd.js"),
    page!("/versions.js", "versions.js"),
    page!("/setup.css", "setup.css"),
    page!("/setupsteps.js", "setupsteps.js"),
    page!("/setupwindow.js", "setupwindow.js"),
    page!("/sidefoot.css", "sidefoot.css"),
    page!("/sidefoot.js", "sidefoot.js"),
    page!("/skillpage.js", "skillpage.js"),
    page!("/sky.js", "sky.js"),
    page!("/skillrows.js", "skillrows.js"),
    page!("/skillsarea.js", "skillsarea.js"),
    page!("/sources.js", "sources.js"),
    page!("/sortcol.js", "sortcol.js"),
    page!("/stack.js", "stack.js"),
    page!("/toolpage.js", "toolpage.js"),
    page!("/toolswitch.js", "toolswitch.js"),
    page!("/updatepane.js", "updatepane.js"),
    page!("/updaterows.js", "updaterows.js"),
    page!("/updaterun.js", "updaterun.js"),
    page!("/updatesarea.js", "updatesarea.js"),
    page!("/usage.js", "usage.js"),
    page!("/usagechart.js", "usagechart.js"),
    page!("/usagedata.js", "usagedata.js"),
    page!("/usagemodal.js", "usagemodal.js"),
    page!("/pluginwizard.js", "pluginwizard.js"),
    page!("/wizard.js", "wizard.js"),
    page!("/wizardparts.js", "wizardparts.js"),
    page!("/wizardsteps.js", "wizardsteps.js"),
    page!("/projectlist.js", "projectlist.js"),
    page!("/workspaces.js", "workspaces.js"),
];

macro_rules! file {
    ($path:literal, $source:literal) => {
        ($path, $source, include_bytes!(concat!("../", $source)) as &[u8])
    };
}

pub const FILES: [(&str, &str, &[u8]); 24] = [
    file!("/fonts/inter-latin-wght.woff2", "web/fonts/inter-latin-wght.woff2"),
    file!("/site.webmanifest", "web/site.webmanifest"),
    file!("/icons/favicon.svg", "web/icons/favicon.svg"),
    file!("/icons/mark.svg", "web/icons/mark.svg"),
    file!("/icons/mark-dark.svg", "web/icons/mark-dark.svg"),
    file!("/icons/safari-pinned-tab.svg", "web/icons/safari-pinned-tab.svg"),
    file!("/favicon.ico", "web/icons/favicon.ico"),
    file!("/icons/favicon-16.png", "web/icons/favicon-16.png"),
    file!("/icons/favicon-32.png", "web/icons/favicon-32.png"),
    file!("/icons/favicon-48.png", "web/icons/favicon-48.png"),
    file!("/icons/apple-touch-icon.png", "../../assets/brand/web/apple-touch-icon.png"),
    file!("/icons/icon-192.png", "../../assets/brand/web/icon-192.png"),
    file!("/icons/icon-512.png", "../../assets/brand/web/icon-512.png"),
    file!("/icons/maskable-192.png", "../../assets/brand/web/maskable-192.png"),
    file!("/icons/maskable-512.png", "../../assets/brand/web/maskable-512.png"),
    file!("/vendor/ace/ace.css", "web/vendor/ace/ace.css"),
    file!("/vendor/ace/ace.js", "web/vendor/ace/ace.js"),
    file!("/vendor/ace/mode-javascript.js", "web/vendor/ace/mode-javascript.js"),
    file!("/vendor/ace/mode-json.js", "web/vendor/ace/mode-json.js"),
    file!("/vendor/ace/mode-markdown.js", "web/vendor/ace/mode-markdown.js"),
    file!("/vendor/ace/mode-python.js", "web/vendor/ace/mode-python.js"),
    file!("/vendor/ace/mode-sh.js", "web/vendor/ace/mode-sh.js"),
    file!("/vendor/ace/mode-toml.js", "web/vendor/ace/mode-toml.js"),
    file!("/vendor/ace/mode-yaml.js", "web/vendor/ace/mode-yaml.js"),
];
const LAUNCH: [(&str, &str); 11] = [
    ("index.html", include_str!("../web/launch.html")),
    ("launch.css", include_str!("../web/launch.css")),
    ("launch.js", include_str!("../web/launch.js")),
    ("launchdeck.css", include_str!("../web/launchdeck.css")),
    ("launchdeck.js", include_str!("../web/launchdeck.js")),
    ("launchfilm.js", include_str!("../web/launchfilm.js")),
    ("launchjourneys.js", include_str!("../web/launchjourneys.js")),
    ("launchshader.js", include_str!("../web/launchshader.js")),
    ("launchsound.js", include_str!("../web/launchsound.js")),
    ("icons/lockup-light.svg", include_str!("../../../assets/brand/lockups/whystack-horizontal-flat-light.svg")),
    ("icons/wordmark-light.svg", include_str!("../../../assets/brand/wordmark/whystack-wordmark-light.svg")),
];
const BROWSE_PAGE: &str = "browse.html";
const PICTURES: [(&str, &str); 2] = [
    ("link-card.png", "../../assets/brand/repository/open-graph-light-1200x630.png"),
    ("launchphoto.jpg", "web/launchphoto.jpg"),
];
const FONT_LICENSE: &str = include_str!("../web/fonts/Inter-LICENSE.txt");
const ACE_LICENSE: &str = include_str!("../web/vendor/ace/LICENSE");

pub fn watch() -> bool {
    WATCH.get().copied().unwrap_or(false)
}

pub fn export(dir: &Path) -> Result<(), String> {
    let registry = crate_dir().join("../../registry");
    if !registry.join("roles").is_dir() {
        return Err("--export needs a clone of whystack-registry in registry/".to_string());
    }
    whystack_stack::find_stack::set_root(&registry);
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot make {}: {e}", dir.display()))?;
    let write =
        |name: &str, text: &str| std::fs::write(dir.join(name), text).map_err(|e| format!("cannot write {name}: {e}"));
    for (_, file, built_in) in PAGES {
        write(if file == "index.html" { BROWSE_PAGE } else { file }, built_in)?;
    }
    for (path, _, built_in) in FILES {
        let file = dir.join(&path[1..]);
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("cannot make {}: {e}", parent.display()))?;
        }
        std::fs::write(&file, built_in).map_err(|e| format!("cannot write {path}: {e}"))?;
    }
    for (file, built_in) in LAUNCH {
        write(file, &with_role_counts(built_in, &registry)?)?;
    }
    for (name, source) in PICTURES {
        let from = crate_dir().join(source);
        std::fs::copy(&from, dir.join(name)).map_err(|e| format!("cannot copy {}: {e}", from.display()))?;
    }
    write("fonts/Inter-LICENSE.txt", FONT_LICENSE)?;
    write("vendor/ace/LICENSE", ACE_LICENSE)?;
    write("install.sh", include_str!("../web/install.sh"))?;
    write("files.json", &repo::files_json(HOSTED_BRANCH)?)?;
    write("changes.json", &repo::changes_json(HOSTED_BRANCH)?)?;
    println!("whystack-ui: wrote the hosted page of {HOSTED_BRANCH} to {}", dir.display());
    Ok(())
}

fn count_skills(registry: &Path) -> Result<usize, String> {
    let dir = registry.join("skills");
    let entries = std::fs::read_dir(&dir).map_err(|e| format!("cannot read {}: {e}", dir.display()))?;
    Ok(entries.filter_map(Result::ok).filter(|entry| entry.path().join("SKILL.md").is_file()).count())
}

fn with_role_counts(page: &str, registry: &Path) -> Result<String, String> {
    let count = |role: &str, keys: &[&str]| -> Result<usize, String> {
        let path = registry.join(format!("roles/{role}/{role}/{role}.toml"));
        let text = std::fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        keys.iter().map(|key| Ok(key_list(&text, key)?.0.len())).sum()
    };
    let mut page = page.replace("{skills.all}", &count_skills(registry)?.to_string());
    for role in ["engineering", "design", "marketing"] {
        for (name, keys) in [("skills", &["skills"][..]), ("plugins", &["inherit", "plugins"])] {
            let slot = format!("{{{role}.{name}}}");
            if page.contains(&slot) {
                page = page.replace(&slot, &(count("core", keys)? + count(role, keys)?).to_string());
            }
        }
    }
    Ok(page)
}

pub fn stamp() -> String {
    static BUILT: OnceLock<String> = OnceLock::new();
    if watch() {
        let pages = PAGES.iter().map(|(_, file, _)| web_dir().join(file));
        let newest = pages
            .chain(FILES.iter().map(|(_, file, _)| crate_dir().join(file)))
            .filter_map(|file| std::fs::metadata(file).ok()?.modified().ok())
            .filter_map(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|age| age.as_nanos())
            .max();
        return newest.unwrap_or(0).to_string();
    }
    BUILT
        .get_or_init(|| {
            let mut hash = DefaultHasher::new();
            PAGES.hash(&mut hash);
            FILES.hash(&mut hash);
            format!("{:016x}", hash.finish())
        })
        .clone()
}

pub struct Served {
    pub kind: &'static str,
    pub bytes: Cow<'static, [u8]>,
    pub keep: bool,
}

pub fn served(path: &str) -> Option<Result<Served, String>> {
    let (path, asked) = match path.strip_prefix("/v/").and_then(|rest| rest.split_once('/')) {
        Some((asked, _)) => (&path["/v/".len() + asked.len()..], Some(asked)),
        None => (path, None),
    };
    let keep = asked.is_some_and(|asked| asked == stamp());
    let page = PAGES.iter().find(|(at, _, _)| *at == path).map(|(_, file, text)| (*file, text.as_bytes(), true));
    let (source, built_in, in_web) =
        page.or_else(|| FILES.iter().find(|(at, _, _)| *at == path).map(|(_, file, bytes)| (*file, *bytes, false)))?;
    let source = if in_web { Cow::Owned(format!("web/{source}")) } else { Cow::Borrowed(source) };
    Some(file_bytes(&source, built_in).map(|bytes| {
        let bytes = if path == "/" {
            Cow::Owned(with_kept_files(&String::from_utf8_lossy(&bytes)).into_bytes())
        } else {
            bytes
        };
        Served { kind: content_type(&source), bytes, keep }
    }))
}

fn with_kept_files(page: &str) -> String {
    let base = format!("/v/{}/", stamp());
    let modules = PAGES
        .iter()
        .filter(|(_, file, _)| file.ends_with(".js") && !["auth.js", "app.js"].contains(file))
        .map(|(_, file, _)| format!("<link rel=\"modulepreload\" href=\"{base}{file}\">\n"));
    let font = format!(
        "<link rel=\"preload\" as=\"font\" type=\"font/woff2\" href=\"{base}fonts/inter-latin-wght.woff2\" crossorigin>\n"
    );
    page.replace("<link rel=\"stylesheet\" href=\"", &format!("<link rel=\"stylesheet\" href=\"{base}"))
        .replace("<script src=\"", &format!("<script src=\"{base}"))
        .replace("<script type=\"module\" src=\"", &format!("<script type=\"module\" src=\"{base}"))
        .replace("</head>", &format!("{font}{}</head>", modules.collect::<String>()))
}

fn file_bytes(source: &str, built_in: &'static [u8]) -> Result<Cow<'static, [u8]>, String> {
    if watch() {
        std::fs::read(crate_dir().join(source)).map(Cow::Owned).map_err(|e| format!("cannot read {source}: {e}\n"))
    } else {
        Ok(Cow::Borrowed(built_in))
    }
}

pub fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

pub fn web_dir() -> PathBuf {
    crate_dir().join("web")
}

pub fn content_type(file: &str) -> &'static str {
    match file.rsplit('.').next() {
        Some("html") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("woff2") => "font/woff2",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        Some("ico") => "image/x-icon",
        Some("webmanifest") => "application/manifest+json",
        Some("js") => "text/javascript; charset=utf-8",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_file_has_its_own_type() {
        for (path, source, built_in) in FILES {
            assert_ne!(content_type(source), "application/octet-stream", "{path}");
            assert!(!built_in.is_empty(), "{path}");
        }
    }

    #[test]
    fn the_page_asks_for_files_that_the_browser_can_keep() {
        let page = served("/").unwrap().unwrap();
        assert!(!page.keep);
        let page = String::from_utf8(page.bytes.into_owned()).unwrap();
        let script = format!("/v/{}/app.js", stamp());
        assert!(page.contains(&format!("<script type=\"module\" src=\"{script}\"")));
        assert!(served(&script).unwrap().unwrap().keep);
        assert!(!served("/v/old/app.js").unwrap().unwrap().keep);
        assert!(!served("/app.js").unwrap().unwrap().keep);
        assert!(served("/v/old/api/files").is_none());
    }

    #[test]
    fn each_picture_is_in_the_kit() {
        assert!(PICTURES.iter().all(|(_, source)| crate_dir().join(source).is_file()));
    }
}
