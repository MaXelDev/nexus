// Notion card: today's tasks, next exam, average health score.
// Official API, internal integration token in the keyring (`notion_token`); the databases
// must be shared with the integration. Property names come from the config.
use crate::config::NotionCfg;
use crate::secrets;
use serde::Serialize;
use serde_json::{json, Value};

#[derive(Serialize)]
pub struct Task {
    title: String,
    subject: String,
    done: bool,
}

#[derive(Serialize)]
pub struct Exam {
    title: String,
    date: String,
}

#[derive(Serialize)]
pub struct Health {
    /// Average score over the window, rounded.
    score: u32,
    days: usize,
}

#[derive(Serialize)]
pub struct Notion {
    tasks: Vec<Task>,
    exam: Option<Exam>,
    health: Option<Health>,
}

fn query(token: &str, db: &str, body: Value) -> Result<Vec<Value>, String> {
    let mut r = crate::http::AGENT.post(&format!("https://api.notion.com/v1/databases/{db}/query"))
        .header("Authorization", &format!("Bearer {token}"))
        .header("Notion-Version", "2022-06-28")
        .send_json(body)
        .map_err(|e| format!("Notion : {e}"))?;
    let v: Value = r.body_mut().read_json().map_err(|e| format!("Notion : {e}"))?;
    Ok(v["results"].as_array().cloned().unwrap_or_default())
}

/// Plain text of a title / rich_text property, or the name of a select / status.
fn text(page: &Value, prop: &str) -> String {
    let p = &page["properties"][prop];
    if let Some(parts) = p["title"].as_array().or(p["rich_text"].as_array()) {
        return parts.iter().filter_map(|t| t["plain_text"].as_str()).collect();
    }
    p["select"]["name"].as_str().or(p["status"]["name"].as_str()).unwrap_or_default().to_string()
}

/// The status can be a checkbox, or a status / select compared with `done_value`.
fn is_done(page: &Value, prop: &str, done_value: &str) -> bool {
    page["properties"][prop]["checkbox"].as_bool().unwrap_or_else(|| !done_value.is_empty() && text(page, prop) == done_value)
}

/// A property the settings panel can offer, with the values of a select or status.
#[derive(Serialize)]
pub struct Prop {
    name: String,
    kind: String,
    options: Vec<String>,
}

#[derive(Serialize)]
pub struct Database {
    id: String,
    title: String,
    props: Vec<Prop>,
}

/// Databases shared with the integration, so nobody has to copy ids or property names.
pub fn databases() -> Result<Vec<Database>, String> {
    let token = secrets::get("notion_token")?;
    let v: Value = crate::http::AGENT.post("https://api.notion.com/v1/search")
        .header("Authorization", &format!("Bearer {token}"))
        .header("Notion-Version", "2022-06-28")
        .send_json(json!({ "filter": { "property": "object", "value": "database" }, "page_size": 100 }))
        .and_then(|mut r| r.body_mut().read_json())
        .map_err(|e| format!("Notion : {e}"))?;
    Ok(read_databases(&v))
}

fn read_databases(v: &Value) -> Vec<Database> {
    v["results"].as_array().into_iter().flatten()
        .filter_map(|d| {
            let title: String = d["title"].as_array()?.iter().filter_map(|t| t["plain_text"].as_str()).collect();
            let mut props: Vec<Prop> = d["properties"].as_object()?.iter().map(|(name, p)| {
                let kind = p["type"].as_str().unwrap_or_default().to_string();
                let options = p[&kind]["options"].as_array().into_iter().flatten().filter_map(|o| o["name"].as_str().map(String::from)).collect();
                Prop { name: name.clone(), kind, options }
            }).collect();
            props.sort_by(|a, b| a.name.cmp(&b.name));
            Some(Database {
                id: d["id"].as_str()?.replace('-', ""),
                title: if title.is_empty() { "Sans titre".into() } else { title },
                props,
            })
        })
        .collect()
}

/// Accepts only YYYY-MM-DD (dates come from the frontend).
fn check_date(d: &str) -> Result<&str, String> {
    let ok = d.len() == 10 && d.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() });
    ok.then_some(d).ok_or_else(|| format!("date invalide : {d}"))
}

/// `today` and `since` are local dates from the frontend, which knows the user's timezone.
pub fn fetch(cfg: &NotionCfg, today: &str, since: &str) -> Result<Notion, String> {
    let (today, since) = (check_date(today)?, check_date(since)?);
    let token = secrets::get("notion_token")?;
    let t = &cfg.tasks;

    let exams = !t.subject.is_empty() && !t.exam_value.is_empty();
    let mut filters = vec![json!({ "property": t.date, "date": { "equals": today } })];
    if exams {
        filters.push(json!({ "property": t.subject, "select": { "does_not_equal": t.exam_value } }));
    }
    let pages = query(&token, &t.database, json!({ "filter": { "and": filters } }))?;
    let mut tasks: Vec<Task> = pages
        .iter()
        .map(|p| Task { title: text(p, &t.title), subject: text(p, &t.subject), done: is_done(p, &t.status, &t.done_value) })
        .collect();
    tasks.sort_by_key(|x| x.done); // done tasks last

    let next = if !exams { vec![] } else {
        query(&token, &t.database, json!({
            "filter": { "and": [
                { "property": t.subject, "select": { "equals": t.exam_value } },
                { "property": t.date, "date": { "on_or_after": today } },
            ]},
            "sorts": [{ "property": t.date, "direction": "ascending" }],
            "page_size": 50,
        }))?
    };
    // "Done" is checked here: the filter would depend on the kind of property used for the status.
    let exam = next.iter().find(|p| !is_done(p, &t.status, &t.done_value)).map(|p| Exam {
        title: text(p, &t.title),
        date: p["properties"][&t.date]["date"]["start"].as_str().unwrap_or_default().to_string(),
    });

    let health = match &cfg.health {
        None => None,
        Some(h) => {
            let pages = query(&token, &h.database, json!({
                "filter": { "and": [
                    { "property": h.filter_property, "select": { "equals": h.filter_value } },
                    { "property": h.date, "date": { "on_or_after": since } },
                ]},
                "page_size": 100,
            }))?;
            let scores: Vec<f64> = pages
                .iter()
                .filter_map(|p| {
                    let f = &p["properties"][&h.score]["formula"];
                    f["number"].as_f64().or(p["properties"][&h.score]["number"].as_f64())
                })
                .collect();
            (!scores.is_empty()).then(|| Health {
                score: (scores.iter().sum::<f64>() / scores.len() as f64).round() as u32,
                days: scores.len(),
            })
        }
    };

    Ok(Notion { tasks, exam, health })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_title_select_status() {
        let p = json!({ "properties": {
            "T": { "title": [{ "plain_text": "TD " }, { "plain_text": "4" }] },
            "S": { "select": { "name": "NRP" } },
            "St": { "status": { "name": "Terminé" } },
        }});
        assert_eq!(text(&p, "T"), "TD 4");
        assert_eq!(text(&p, "S"), "NRP");
        assert_eq!(text(&p, "St"), "Terminé");
        assert_eq!(text(&p, "missing"), "");
    }

    #[test]
    fn done_from_checkbox_or_value() {
        let p = json!({ "properties": { "C": { "checkbox": true }, "St": { "status": { "name": "Fait" } } } });
        assert!(is_done(&p, "C", "") && is_done(&p, "St", "Fait"));
        assert!(!is_done(&p, "St", "") && !is_done(&p, "", ""));
    }

    #[test]
    fn lists_databases_with_their_options() {
        let v = json!({ "results": [{ "id": "0123-ab", "title": [{ "plain_text": "Tâches" }], "properties": {
            "Nom": { "type": "title", "title": {} },
            "État": { "type": "status", "status": { "options": [{ "name": "À faire" }, { "name": "Fait" }] } },
        }}]});
        let d = read_databases(&v);
        assert_eq!((d[0].id.as_str(), d[0].title.as_str(), d[0].props.len()), ("0123ab", "Tâches", 2));
        assert_eq!(d[0].props.iter().find(|p| p.kind == "status").unwrap().options, ["À faire", "Fait"]);
    }

    #[test]
    fn date_check() {
        assert!(check_date("2026-11-15").is_ok());
        assert!(check_date("2026-11-1").is_err());
        assert!(check_date("2026/11/15").is_err());
    }
}
