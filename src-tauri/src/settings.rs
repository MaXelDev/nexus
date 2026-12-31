// Settings panel: reads config.toml as plain JSON for the page, and writes the edited sections back
// with `toml_edit`, which keeps the user's comments and layout (the `toml` crate would drop them).
// Secrets go the other way only: the page can store one or ask whether it exists, never read it.
use crate::{config, launcher, mail, notion, secrets, transport, weather};
use serde_json::{json, Map, Value as Json};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use toml_edit::{Array, ArrayOfTables, DocumentMut, Item, Table, TableLike, Value};

/// Sections the panel may edit. Anything else in the file (relay, shortcut…) is left alone.
const SECTIONS: [&str; 5] = ["apps", "commands", "weather", "transport", "notion"];
const MAIL: &str = "mail";

fn read(path: &Path) -> Result<String, String> {
    match std::fs::read_to_string(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        r => r.map_err(|e| format!("config.toml illisible : {e}")),
    }
}

/// The editable sections as JSON. Array entries get `_i`, their index in the file, so that `save`
/// can find the original entry (and its comments) again after a move or a deletion.
fn to_json(text: &str) -> Result<Json, String> {
    let cfg: config::Config = toml::from_str(text).map_err(|e| format!("config.toml invalide : {e}"))?;
    let mut all: Map<String, Json> = toml::from_str(text).map_err(|e| format!("config.toml invalide : {e}"))?;
    all.retain(|k, _| SECTIONS.contains(&k.as_str()) || k == MAIL);
    if let Some(Json::Array(_)) = all.get("apps") {
    } else {
        // No [[apps]] in the file: show the stock apps NEXUS really displays.
        let apps = cfg.apps.iter().map(|a| json!({ "name": a.name, "desktop": a.desktop })).collect();
        all.insert("apps".into(), Json::Array(apps));
        return Ok(index_entries(all, &["commands", MAIL]));
    }
    Ok(index_entries(all, &["apps", "commands", MAIL]))
}

fn index_entries(mut all: Map<String, Json>, keys: &[&str]) -> Json {
    for k in keys {
        for (i, e) in all.get_mut(*k).and_then(Json::as_array_mut).into_iter().flatten().enumerate() {
            e["_i"] = json!(i);
        }
    }
    Json::Object(all)
}

/// A JSON scalar or list of scalars as a TOML value.
fn to_value(v: &Json) -> Result<Value, String> {
    Ok(match v {
        Json::String(s) => s.as_str().into(),
        Json::Bool(b) => (*b).into(),
        Json::Number(n) => match n.as_i64() {
            Some(i) => i.into(),
            None => n.as_f64().ok_or("nombre invalide")?.into(),
        },
        Json::Array(a) => Value::Array(a.iter().map(to_value).collect::<Result<Array, _>>()?),
        _ => return Err("valeur inattendue".into()),
    })
}

fn same(old: &Value, new: &Json) -> bool {
    toml::from_str::<Json>(&format!("v = {}", old.to_string().trim())).is_ok_and(|j| j["v"] == *new)
}

/// Apply `new` on top of `table`: null removes a key, a missing key is left as it is.
fn merge(table: &mut dyn TableLike, new: &Map<String, Json>) -> Result<(), String> {
    for (k, v) in new {
        match v {
            _ if k == "_i" => {}
            Json::Null => {
                table.remove(k);
            }
            Json::Object(o) => {
                if table.get(k).is_none_or(|i| !i.is_table_like()) {
                    let mut t = Table::new();
                    // [notion] only holds [notion.tasks]: don't print an empty header for it.
                    t.set_implicit(o.values().all(Json::is_object));
                    table.insert(k, Item::Table(t));
                }
                merge(table.get_mut(k).and_then(Item::as_table_like_mut).expect("just inserted"), o)?;
            }
            _ => match table.get_mut(k).and_then(Item::as_value_mut) {
                Some(old) if same(old, v) => {}
                Some(old) => {
                    let decor = old.decor().clone(); // spacing and the comment at the end of the line
                    *old = to_value(v)?;
                    *old.decor_mut() = decor;
                }
                None => {
                    table.insert(k, Item::Value(to_value(v)?));
                }
            },
        }
    }
    Ok(())
}

/// Rebuild an [[array]] in the order given by the page, each entry starting from its original table.
fn merge_entries(doc: &mut DocumentMut, key: &str, new: &[Json]) -> Result<(), String> {
    let old = match doc.remove(key).map(Item::into_array_of_tables) {
        Some(Ok(a)) => a,
        _ => ArrayOfTables::new(),
    };
    if new.is_empty() {
        doc.insert(key, Item::Value(Value::Array(Array::new())));
        return Ok(());
    }
    let mut out = ArrayOfTables::new();
    for (slot, e) in new.iter().enumerate() {
        let e = e.as_object().ok_or("entrée inattendue")?;
        let mut t = e.get("_i").and_then(Json::as_u64).and_then(|i| old.get(i as usize)).cloned().unwrap_or_default();
        merge(&mut t, e)?;
        // toml_edit prints tables by position: reuse the original slots so a move really moves.
        t.set_position(old.get(slot).or(old.iter().last()).and_then(Table::position));
        out.push(t);
    }
    // The comment above the first entry documents the whole section: it stays at the top.
    if let (Some(first), true) = (old.get(0), new[0]["_i"] != json!(0)) {
        let title = first.decor().prefix().cloned();
        for t in out.iter_mut().filter(|t| t.decor().prefix().and_then(|p| p.as_str()) == title.as_ref().and_then(|p| p.as_str())) {
            t.decor_mut().set_prefix("\n");
        }
        if let (Some(t), Some(p)) = (out.get_mut(0), title) {
            t.decor_mut().set_prefix(p);
        }
    }
    doc.insert(key, Item::ArrayOfTables(out));
    Ok(())
}

/// `text` with the edited sections applied. The result is checked: it must load as a NEXUS config.
fn apply(text: &str, sections: &Map<String, Json>) -> Result<String, String> {
    let mut doc: DocumentMut = text.parse().map_err(|e| format!("config.toml invalide : {e}"))?;
    for (k, v) in sections {
        if !SECTIONS.contains(&k.as_str()) && k != MAIL {
            return Err(format!("section « {k} » non modifiable"));
        }
        match v {
            Json::Array(a) => merge_entries(&mut doc, k, a)?,
            _ => merge(doc.as_table_mut(), &Map::from_iter([(k.clone(), v.clone())]))?,
        }
    }
    let out = doc.to_string();
    let cfg = toml::from_str::<config::Config>(&out).map_err(|e| format!("Réglage incomplet : {}", e.message()))?;
    if cfg.apps.iter().any(|a| a.desktop.is_empty()) {
        return Err("Une appli de la liste n'est pas choisie.".into());
    }
    if cfg.commands.iter().any(|c| c.command.trim().is_empty()) {
        return Err("Une commande est vide.".into());
    }
    if cfg.mail.iter().any(|m| matches!(&m.kind, config::MailKind::Imap { host, .. } if host.is_empty())) {
        return Err("Une boîte mail n'a pas de serveur IMAP.".into());
    }
    Ok(out)
}

/// No config file yet: the page opens the settings by itself.
#[tauri::command]
pub fn first_run() -> bool {
    !config::dir().join("config.toml").exists()
}

#[tauri::command]
pub fn settings_load() -> Result<Json, String> {
    to_json(&read(&config::dir().join("config.toml"))?)
}

#[tauri::command]
pub fn settings_save(sections: Map<String, Json>) -> Result<Json, String> {
    let dir = config::dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join("config.toml");
    let path = path.canonicalize().unwrap_or(path); // keep a dotfiles symlink a symlink
    let text = read(&path)?;
    let out = apply(&text, &sections)?;
    let err = |e: std::io::Error| format!("config.toml non enregistré : {e}");
    if path.exists() {
        std::fs::copy(&path, dir.join("config.toml.bak")).map_err(err)?;
    }
    // Write next to it then rename: a crash can't leave a half-written config.
    let tmp = path.with_extension("toml.tmp");
    std::fs::write(&tmp, &out).map_err(err)?;
    if let Ok(m) = std::fs::metadata(&path) {
        std::fs::set_permissions(&tmp, m.permissions()).map_err(err)?;
    }
    std::fs::rename(&tmp, &path).map_err(err)?;
    to_json(&out)
}

/// Keyring entries the panel may touch: fixed names, or `<secret_prefix>_user` / `_password` of an IMAP box.
fn check_key(key: &str) -> Result<(), String> {
    let fixed = ["notion_token", "gmail_client_id", "gmail_client_secret", "gmail_refresh_token"].contains(&key);
    let pair = key.strip_suffix("_user").or(key.strip_suffix("_password")).is_some_and(|p| !p.is_empty());
    let reserved = key == "android_keystore_password"; // signs the Android app (scripts/android-release.sh)
    let plain = key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    ((fixed || pair) && plain && !reserved).then_some(()).ok_or_else(|| "nom de secret refusé".into())
}

#[tauri::command]
pub async fn secrets_present(keys: Vec<String>) -> Vec<bool> {
    // Off the main thread: a locked keyring opens a password prompt and waits for it.
    tauri::async_runtime::spawn_blocking(move || {
        keys.iter().map(|k| check_key(k).is_ok() && secrets::get(k).is_ok()).collect()
    })
    .await
    .unwrap_or_default()
}

#[tauri::command]
pub async fn secret_set(key: String, value: String) -> Result<(), String> {
    check_key(&key)?;
    tauri::async_runtime::spawn_blocking(move || secrets::set(&key, value.trim())).await.map_err(|e| e.to_string())?
}

/// Try one service with the saved settings; Ok = a short sentence for the user.
#[tauri::command]
pub async fn service_test(service: String, index: usize, today: String, since: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let cfg = config::load();
        let off = || format!("{service} : section absente");
        match service.as_str() {
            "weather" => weather::fetch(cfg.weather.as_ref().ok_or_else(off)?).map(|_| "Météo reçue".into()),
            "transport" => transport::fetch(cfg.transport.as_ref().ok_or_else(off)?).map(|b| format!("{} passages reçus", b.len())),
            "notion" => notion::fetch(cfg.notion.as_ref().ok_or_else(off)?, &today, &since).map(|_| "Bases Notion lues".into()),
            "mail" => mail::fetch(cfg.mail.get(index).ok_or_else(off)?).map(|m| format!("Connecté, {} mails trouvés", m.len())),
            _ => Err("service inconnu".into()),
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(serde::Serialize)]
pub struct Place {
    name: String,
    detail: String,
    latitude: f64,
    longitude: f64,
}

/// City search (Open-Meteo geocoding, free, no key), so nobody has to look up coordinates.
#[tauri::command]
pub async fn find_place(name: String) -> Result<Vec<Place>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let r: Json = crate::http::AGENT
            .get("https://geocoding-api.open-meteo.com/v1/search")
            .query("name", &name)
            .query("count", "5")
            .query("language", "fr")
            .call()
            .and_then(|mut r| r.body_mut().read_json())
            .map_err(|e| format!("Recherche de ville : {e}"))?;
        let s = |v: &Json| v.as_str().unwrap_or_default().to_string();
        Ok(r["results"].as_array().into_iter().flatten()
            .filter_map(|p| Some(Place {
                name: s(&p["name"]),
                detail: [s(&p["admin1"]), s(&p["country"])].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", "),
                latitude: p["latitude"].as_f64()?,
                longitude: p["longitude"].as_f64()?,
            }))
            .collect())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn installed_apps() -> Vec<launcher::Installed> {
    launcher::installed()
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn find_stops(provider: String, name: String) -> Result<Vec<transport::Stop>, String> {
    blocking(move || transport::find_stops(&provider, &name)).await
}

#[tauri::command]
pub async fn notion_databases() -> Result<Vec<notion::Database>, String> {
    blocking(notion::databases).await
}

#[tauri::command]
pub async fn mail_folders(host: String, port: u16, prefix: String) -> Result<Vec<mail::Folder>, String> {
    check_key(&format!("{prefix}_user"))?;
    blocking(move || mail::folders(&host, port, &prefix)).await
}

/// Google consent in the browser, then the refresh token lands in the keyring. Same script as the
/// command line, embedded because the .rpm doesn't ship `scripts/`. `timeout`: a closed tab must not wait forever.
#[tauri::command]
pub async fn gmail_connect() -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(|| {
        let mut child = Command::new("timeout")
            .args(["300", "python3", "/dev/stdin"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("python3 : {e}"))?;
        child.stdin.take().expect("piped").write_all(include_bytes!("../../scripts/gmail-auth.py")).map_err(|e| e.to_string())?;
        let out = child.wait_with_output().map_err(|e| e.to_string())?;
        let last = String::from_utf8_lossy(&out.stderr).trim().lines().last().unwrap_or("délai dépassé").to_string();
        out.status.success().then_some(()).ok_or(last)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXAMPLE: &str = include_str!("../../config.example.toml");

    fn obj(v: Json) -> Map<String, Json> {
        v.as_object().unwrap().clone()
    }

    #[test]
    fn saving_unchanged_sections_changes_nothing() {
        assert_eq!(apply(EXAMPLE, &obj(to_json(EXAMPLE).unwrap())).unwrap(), EXAMPLE);
    }

    #[test]
    fn edits_keep_comments_and_other_sections() {
        let mut j = obj(to_json(EXAMPLE).unwrap());
        j["notion"]["tasks"]["title"] = json!("Nom");
        j["weather"]["place"] = json!("Paris \"é\"");
        j["mail"][1]["open_url"] = Json::Null;
        let out = apply(EXAMPLE, &j).unwrap();
        assert!(out.contains("title = \"Nom\"         # title property"));
        assert!(!out.contains("webmail.example.org") && out.contains("[appearance]"));
        assert_eq!(to_json(&out).unwrap()["weather"]["place"], "Paris \"é\"");
        assert_eq!(out.matches('#').count(), EXAMPLE.matches('#').count());
    }

    #[test]
    fn entries_can_move_leave_and_arrive() {
        let mut j = obj(to_json(EXAMPLE).unwrap());
        let a = j["apps"].as_array_mut().unwrap();
        a.reverse();
        a.remove(1);
        a.push(json!({ "name": "Notes", "desktop": "org.gnome.Notes" }));
        let out = apply(EXAMPLE, &j).unwrap();
        let names: Vec<_> = to_json(&out).unwrap()["apps"].as_array().unwrap().iter().map(|a| a["name"].as_str().unwrap().to_string()).collect();
        assert_eq!(names, ["Terminal", "Firefox", "Notes"]);
        assert_eq!(out.matches("# App launcher").count(), 1);
        assert!(out.find("# App launcher") < out.find("\"Terminal\"") && out.find("\"Notes\"") < out.find("[[commands]]"));
    }

    #[test]
    fn empty_and_missing_sections() {
        let out = apply("shortcut = \"\"\n[weather]\nlatitude = 1\nlongitude = 2\n",
            &obj(json!({ "apps": [], "weather": null, "notion": { "tasks": { "database": "x", "title": "a", "subject": "b", "date": "c", "status": "d", "done_value": "e", "exam_value": "f" } } }))).unwrap();
        let c: config::Config = toml::from_str(&out).unwrap();
        assert!(c.apps.is_empty() && c.weather.is_none() && c.notion.is_some() && !out.contains("[notion]\n"));
        assert_eq!(to_json("").unwrap()["apps"].as_array().unwrap().len(), toml::from_str::<config::Config>("").unwrap().apps.len());
        let back = apply(&out, &obj(json!({ "apps": [{ "name": "A", "desktop": "a" }] }))).unwrap();
        assert_eq!(to_json(&back).unwrap()["apps"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn refuses_what_would_break_the_config() {
        assert!(apply(EXAMPLE, &obj(json!({ "weather": { "latitude": null } }))).is_err());
        assert!(apply(EXAMPLE, &obj(json!({ "apps": [{ "name": "", "desktop": "" }] }))).is_err());
        assert!(apply(EXAMPLE, &obj(json!({ "relay": { "url": "https://x" } }))).is_err());
        assert!(apply("not toml", &Map::new()).is_err() && to_json("apps = 3").is_err());
    }

    #[test]
    fn only_known_secret_names() {
        assert!(["notion_token", "work_user", "grandlyon_password"].iter().all(|k| check_key(k).is_ok()));
        assert!(["relay_admin_token", "_user", "a b_user", "android_keystore_password"].iter().all(|k| check_key(k).is_err()));
    }
}
