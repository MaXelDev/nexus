// Command buttons: each opens a new terminal window running the command in an interactive
// shell (so zsh aliases work), then stays on that shell to show the result.
use crate::config::{expand_home, CommandEntry};
use std::path::Path;
use std::process::Command;

#[derive(serde::Serialize)]
pub struct CommandState {
    label: String,
    subtitle: String,
    enabled: bool,
    /// Some(..) only for commands that depend on a path (e.g. a USB key): drives the green/grey dot.
    indicator: Option<bool>,
}

fn available(c: &CommandEntry) -> bool {
    c.requires_path.as_ref().is_none_or(|p| expand_home(p).exists())
}

pub fn states(entries: &[CommandEntry]) -> Vec<CommandState> {
    entries
        .iter()
        .map(|c| {
            let ok = available(c);
            let subtitle = match (&c.subtitle_unavailable, ok) {
                (Some(s), false) => s.clone(),
                _ => c.subtitle.clone(),
            };
            CommandState { label: c.label.clone(), subtitle, enabled: ok, indicator: c.requires_path.as_ref().map(|_| ok) }
        })
        .collect()
}

/// Terminals we know how to start, best first, with the options that come before the command.
/// `{}` is the working directory.
const TERMINALS: [(&str, &[&str]); 9] = [
    ("wezterm", &["start", "--cwd", "{}", "--"]),
    ("ptyxis", &["--new-window", "--working-directory={}", "--"]), // Fedora Workstation's default
    ("kgx", &["--working-directory={}", "--"]),
    ("gnome-terminal", &["--working-directory={}", "--"]),
    ("konsole", &["--workdir", "{}", "-e"]),
    ("kitty", &["--directory", "{}"]),
    ("alacritty", &["--working-directory", "{}", "-e"]),
    ("foot", &["--working-directory={}"]),
    ("xterm", &["-e"]),
];

fn in_path(name: &str) -> bool {
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(name).is_file()))
}

pub fn run(c: &CommandEntry) -> Result<(), String> {
    if !available(c) {
        return Err(format!("« {} » indisponible", c.label));
    }
    let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/bash".into());
    let cwd = expand_home(c.cwd.as_deref().unwrap_or("~"));
    let cwd = if Path::new(&cwd).is_dir() { cwd } else { expand_home("~") };
    // Args are passed as a list, so the command string is never re-split by us; only the
    // user's own shell interprets it, exactly as if typed in a terminal.
    let (terminal, options) = TERMINALS.iter().find(|(name, _)| in_path(name)).ok_or("aucun terminal trouvé")?;
    let mut child = Command::new(terminal)
        .args(options.iter().map(|o| o.replace("{}", &cwd.to_string_lossy())))
        .args([&shell, "-ic", &format!("{}; exec {shell}", c.command)])
        .current_dir(&cwd)
        .spawn()
        .map_err(|e| format!("{terminal} : {e}"))?;
    std::thread::spawn(move || child.wait());
    Ok(())
}
