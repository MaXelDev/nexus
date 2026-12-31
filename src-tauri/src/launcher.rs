// App launcher: resolves each configured desktop id to its .desktop file and real icon.
use crate::config::{expand_home, AppEntry};
use gtk::prelude::IconThemeExt;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(serde::Serialize)]
pub struct App {
    name: String,
    pub icon: Option<PathBuf>,
    found: bool,
}

/// Where .desktop files live: user dir first, then system and Flatpak exports.
fn app_dirs() -> Vec<PathBuf> {
    let mut dirs = vec![expand_home("~/.local/share/applications")];
    let sys = std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    dirs.extend(sys.split(':').filter(|d| !d.is_empty()).map(|d| Path::new(d).join("applications")));
    // Not always in XDG_DATA_DIRS when launched outside a full session (e.g. from a terminal).
    dirs.push(expand_home("~/.local/share/flatpak/exports/share/applications"));
    dirs.push("/var/lib/flatpak/exports/share/applications".into());
    dirs
}

pub fn desktop_file(id: &str) -> Option<PathBuf> {
    app_dirs().into_iter().map(|d| d.join(format!("{id}.desktop"))).find(|p| p.is_file())
}

/// `Icon=` is either an absolute path (sometimes without extension) or a theme icon name.
/// Must run on the GTK main thread (sync Tauri commands do).
fn icon_path(icon: &str) -> Option<PathBuf> {
    let p = Path::new(icon);
    if p.is_absolute() {
        return std::iter::once(p.to_path_buf())
            .chain(["png", "svg"].iter().map(|e| p.with_extension(e)))
            .find(|c| c.is_file());
    }
    let theme = gtk::IconTheme::default()?; // the user's active icon theme
    theme.lookup_icon(icon, 64, gtk::IconLookupFlags::FORCE_SIZE)?.filename()
}

fn read_icon_key(desktop: &Path) -> Option<String> {
    let text = std::fs::read_to_string(desktop).ok()?;
    text.lines().find_map(|l| l.strip_prefix("Icon=")).map(|s| s.trim().to_string())
}

pub fn resolve(entries: &[AppEntry]) -> Vec<App> {
    entries
        .iter()
        .map(|e| {
            let file = desktop_file(&e.desktop);
            if file.is_none() {
                eprintln!("nexus: app « {} » introuvable ({}.desktop)", e.name, e.desktop);
            }
            let icon = file.as_deref().and_then(read_icon_key).and_then(|i| icon_path(&i));
            App { name: e.name.clone(), icon, found: file.is_some() }
        })
        .collect()
}

pub fn launch(entry: &AppEntry) -> Result<(), String> {
    let mut child = Command::new("gtk-launch").arg(&entry.desktop).spawn().map_err(|e| e.to_string())?;
    // Reap the short-lived gtk-launch process so it doesn't stay as a zombie.
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// An installed application, for the picker of the settings panel.
#[derive(serde::Serialize)]
pub struct Installed {
    id: String,
    name: String,
}

/// Name to show for a .desktop file, or None when menus must not list it.
fn menu_name(text: &str, lang: &str) -> Option<String> {
    // Only the main group: [Desktop Action …] groups have their own Name=.
    let keys: std::collections::HashMap<&str, &str> = text
        .lines()
        .skip_while(|l| l.trim() != "[Desktop Entry]")
        .skip(1)
        .take_while(|l| !l.starts_with('['))
        .filter_map(|l| l.split_once('=').map(|(k, v)| (k.trim(), v.trim())))
        .collect();
    let on = |k: &str| keys.get(k) == Some(&"true");
    if keys.get("Type") != Some(&"Application") || on("NoDisplay") || on("Hidden") {
        return None;
    }
    keys.get(format!("Name[{lang}]").as_str()).or(keys.get("Name")).map(|s| s.to_string())
}

pub fn installed() -> Vec<Installed> {
    let lang = std::env::var("LANG").unwrap_or_default();
    let lang = lang.split(['_', '.']).next().unwrap_or_default();
    let mut seen = std::collections::HashSet::new();
    let mut out: Vec<Installed> = app_dirs()
        .iter()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flatten()
        .flatten()
        .filter_map(|f| {
            let id = f.file_name().to_str()?.strip_suffix(".desktop")?.to_string();
            // First directory wins, even when it hides the app (that's how users override an entry).
            if !seen.insert(id.clone()) {
                return None;
            }
            let name = menu_name(&std::fs::read_to_string(f.path()).ok()?, lang)?;
            Some(Installed { id, name })
        })
        .collect();
    out.sort_by_key(|a| a.name.to_lowercase());
    out
}

#[cfg(test)]
mod tests {
    use super::menu_name;

    #[test]
    fn menu_name_is_localized_and_skips_hidden() {
        let d = "[Desktop Entry]\nType=Application\nName=Files\nName[fr]=Fichiers\n[Desktop Action x]\nName=New\nNoDisplay=true\n";
        assert_eq!(menu_name(d, "fr").as_deref(), Some("Fichiers"));
        assert_eq!(menu_name(d, "de").as_deref(), Some("Files"));
        assert_eq!(menu_name(&d.replace("Name=Files", "Name=Files\nNoDisplay=true"), "fr"), None);
    }
}
