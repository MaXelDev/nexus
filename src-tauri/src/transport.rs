// Next departures, from one of two providers:
// - "transitous": free community service covering many countries, no account. https://transitous.org/api/
// - "tcl": Lyon's real-time dataset on data.grandlyon.com, HTTP Basic auth with the account stored in
//   the keyring (grandlyon_user / grandlyon_password).
// To add another network: write a `fetch_<provider>` returning Vec<Departure> and match on `provider`.
use crate::config::TransportCfg;
use crate::secrets;
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Serialize)]
pub struct Departure {
    line: String,
    direction: String,
    /// Local time "YYYY-MM-DD HH:MM:SS" (TCL) or ISO 8601 with a zone; the frontend turns it into "N min".
    at: String,
}

#[derive(Deserialize)]
struct TclResp {
    values: Vec<TclRow>,
}
#[derive(Deserialize)]
struct TclRow {
    ligne: String,
    direction: String,
    heurepassage: String,
}

#[derive(Serialize)]
pub struct Board {
    stop: String,
    departures: Vec<Departure>,
}

impl Board {
    pub fn len(&self) -> usize {
        self.departures.len()
    }
}

pub fn fetch(cfg: &TransportCfg) -> Result<Board, String> {
    let departures = match cfg.provider.as_str() {
        "tcl" => fetch_tcl(cfg)?,
        "transitous" => fetch_transitous(cfg)?,
        other => return Err(format!("transport : fournisseur « {other} » inconnu")),
    };
    Ok(Board { stop: cfg.stop_name.clone(), departures })
}

fn fetch_tcl(cfg: &TransportCfg) -> Result<Vec<Departure>, String> {
    let creds = format!("{}:{}", secrets::get("grandlyon_user")?, secrets::get("grandlyon_password")?);
    let auth = format!("Basic {}", base64::engine::general_purpose::STANDARD.encode(creds));
    let mut out = Vec::new();
    for id in &cfg.stop_ids {
        let url = format!(
            "https://data.grandlyon.com/fr/datapusher/ws/rdata/tcl_sytral.tclpassagearret/all.json?field=id&value={id}&maxfeatures=100"
        );
        let r: TclResp = crate::http::AGENT.get(&url)
            .header("Authorization", &auth)
            .call()
            .and_then(|mut r| r.body_mut().read_json())
            .map_err(|e| format!("TCL : {e}"))?; // ureq errors never contain request headers
        out.extend(
            r.values
                .into_iter()
                .filter(|v| cfg.lines.is_empty() || cfg.lines.contains(&v.ligne))
                .map(|v| Departure { line: v.ligne, direction: v.direction, at: v.heurepassage }),
        );
    }
    Ok(out)
}

// ---------- Transitous ----------

const TRANSITOUS: &str = "https://api.transitous.org/api";
/// Transitous asks apps to give their name, version and a contact.
const APP: &str = concat!("nexus-dashboard/", env!("CARGO_PKG_VERSION"), " (+https://github.com/MaXelDev/nexus)");

fn transitous(path: &str, query: &[(&str, &str)]) -> Result<Value, String> {
    crate::http::AGENT.get(&format!("{TRANSITOUS}/{path}"))
        .header("User-Agent", APP)
        .query_pairs(query.iter().copied())
        .call()
        .and_then(|mut r| r.body_mut().read_json())
        .map_err(|e| format!("Transitous : {e}"))
}

fn fetch_transitous(cfg: &TransportCfg) -> Result<Vec<Departure>, String> {
    if cfg.stop_id.is_empty() {
        return Err("transport : aucun arrêt choisi".into());
    }
    Ok(read_stop_times(&transitous("v5/stoptimes", &[("stopId", &cfg.stop_id), ("n", "60")])?, &cfg.lines))
}

fn read_stop_times(v: &Value, lines: &[String]) -> Vec<Departure> {
    let s = |v: &Value| v.as_str().unwrap_or_default().to_string();
    v["stopTimes"].as_array().into_iter().flatten()
        .filter(|t| t["place"]["cancelled"] != true && t["cancelled"] != true && t["tripCancelled"] != true)
        .map(|t| Departure { line: s(&t["routeShortName"]), direction: s(&t["headsign"]), at: s(&t["place"]["departure"]) })
        .filter(|d| !d.at.is_empty() && (lines.is_empty() || lines.contains(&d.line)))
        .collect()
}

// ---------- stop search, for the settings panel ----------

/// A stop to pick: `id` for Transitous, `ids` for TCL.
#[derive(Serialize)]
pub struct Stop {
    name: String,
    detail: String,
    id: String,
    ids: Vec<u32>,
}

/// Lowercase without accents or punctuation, so "hotel de ville" finds "Hôtel de Ville".
fn plain(s: &str) -> String {
    let base = |c: char| match c {
        'à' | 'â' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'î' | 'ï' => 'i',
        'ô' | 'ö' => 'o',
        'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        c if c.is_alphanumeric() => c,
        _ => ' ',
    };
    s.to_lowercase().chars().map(base).collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn find_stops(provider: &str, name: &str) -> Result<Vec<Stop>, String> {
    if provider == "tcl" {
        // The stop list is public; only the departures need an account. No partial search on the
        // server, so the whole list (3 MB) is read once per search.
        let v: Value = crate::http::AGENT.get("https://data.grandlyon.com/fr/datapusher/ws/rdata/tcl_sytral.tclarret/all.json?maxfeatures=-1")
            .call()
            .and_then(|mut r| r.body_mut().read_json())
            .map_err(|e| format!("Arrêts TCL : {e}"))?;
        return Ok(tcl_stops(&v, name));
    }
    let v = transitous("v1/geocode", &[("text", name), ("type", "STOP")])?;
    Ok(v.as_array().into_iter().flatten()
        .filter_map(|p| Some(Stop {
            name: p["name"].as_str()?.into(),
            detail: place(p),
            id: p["id"].as_str()?.into(),
            ids: vec![],
        }))
        .take(8)
        .collect())
}

/// "Lyon, Auvergne-Rhône-Alpes": the city (admin level 8, or 7 and below) then the region (4).
fn place(p: &Value) -> String {
    let area = |levels: &[f64]| {
        levels.iter().find_map(|l| p["areas"].as_array()?.iter().find(|a| a["adminLevel"].as_f64() == Some(*l))?["name"].as_str())
    };
    let mut out: Vec<&str> = [area(&[8.0, 7.0, 6.0]), area(&[4.0]), p["country"].as_str()].into_iter().flatten().collect();
    out.dedup();
    out.join(", ")
}

/// One entry per stop name and town, holding the ids of every platform.
fn tcl_stops(v: &Value, name: &str) -> Vec<Stop> {
    let wanted = plain(name);
    let mut found: Vec<(Stop, Vec<String>, String)> = Vec::new();
    for r in v["values"].as_array().into_iter().flatten() {
        let (Some(nom), Some(id)) = (r["nom"].as_str(), r["id"].as_u64().and_then(|i| u32::try_from(i).ok())) else { continue };
        if wanted.is_empty() || !plain(nom).contains(&wanted) {
            continue;
        }
        let town = r["commune"].as_str().unwrap_or_default().to_string();
        // "D:A,JD334:R" = line:direction pairs.
        let lines = r["desserte"].as_str().unwrap_or_default().split(',').filter_map(|l| l.split(':').next()).filter(|l| !l.is_empty()).map(String::from);
        let i = found.iter().position(|(s, _, t)| s.name == nom && *t == town).unwrap_or_else(|| {
            found.push((Stop { name: nom.into(), detail: String::new(), id: String::new(), ids: vec![] }, vec![], town));
            found.len() - 1
        });
        found[i].0.ids.push(id);
        found[i].1.extend(lines);
    }
    // Exact name first, then the shortest ones.
    found.sort_by_key(|(s, _, _)| (plain(&s.name) != wanted, s.name.len()));
    found.into_iter().take(8).map(|(mut s, mut lines, town)| {
        lines.sort();
        lines.dedup();
        s.detail = [town, lines.join(", ")].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ");
        s
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn stop_times_skip_cancelled_and_filter_lines() {
        let t = |line: &str, cancelled: bool| json!({ "routeShortName": line, "headsign": "X", "place": { "departure": "2026-12-31T12:58:00Z", "cancelled": cancelled } });
        let v = json!({ "stopTimes": [t("A", false), t("A", true), t("B", false)] });
        assert_eq!(read_stop_times(&v, &[]).len(), 2);
        assert_eq!(read_stop_times(&v, &["B".into()]).iter().map(|d| d.line.as_str()).collect::<Vec<_>>(), ["B"]);
    }

    #[test]
    fn tcl_platforms_are_grouped_by_name_and_town() {
        let r = |id: u32, nom: &str, town: &str, d: &str| json!({ "id": id, "nom": nom, "commune": town, "desserte": d });
        let v = json!({ "values": [r(1, "Hôtel de Ville Nord", "Lyon", "C3:A"), r(2, "Hôtel de Ville", "Lyon", "A:A,C:A"), r(3, "Hôtel de Ville", "Lyon", "A:R"), r(4, "Gare", "Lyon", "B:A")] });
        let s = tcl_stops(&v, "hotel de VILLE");
        assert_eq!(s.iter().map(|x| (x.ids.clone(), x.detail.as_str())).collect::<Vec<_>>(), [(vec![2, 3], "Lyon · A, C"), (vec![1], "Lyon · C3")]);
        assert!(tcl_stops(&v, " ").is_empty());
    }

    /// Network: `cargo test live_stops -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_stops() {
        for (p, n) in [("transitous", "Homme de Fer"), ("transitous", "Vieux-Port Marseille"), ("tcl", "bellecour")] {
            let s = find_stops(p, n).unwrap();
            println!("{p} {n}: {:?}", s.iter().map(|x| format!("{} ({}) {}", x.name, x.detail, x.ids.len())).collect::<Vec<_>>());
            if p == "transitous" {
                let cfg: TransportCfg = toml::from_str(&format!("provider = \"transitous\"\nstop_id = {:?}", s[0].id)).unwrap();
                println!("  {} passages", fetch(&cfg).unwrap().len());
            }
        }
    }
}
