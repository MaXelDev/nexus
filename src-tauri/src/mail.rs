// Mail card: messages carrying an "urgent" or "to do" label (Gmail) / sitting in those folders (IMAP).
// Read-only everywhere: Gmail scope gmail.readonly, IMAP mailboxes opened with EXAMINE and headers
// fetched with RFC822.HEADER (= BODY.PEEK[HEADER]), so nothing is marked as read.
use crate::config::{MailCfg, MailKind};
use crate::secrets;
use serde::Serialize;
use serde_json::Value;

const MAX_PER_GROUP: usize = 10;

#[derive(Serialize)]
pub struct Message {
    from: String,
    subject: String,
    urgent: bool,
    /// Opened in the browser on click.
    url: String,
}

#[derive(Serialize)]
pub struct Mailbox {
    name: String,
    label: String,
    /// None = this box failed; the other boxes still show.
    messages: Option<Vec<Message>>,
}

pub fn fetch(b: &MailCfg) -> Result<Vec<Message>, String> {
    match &b.kind {
        MailKind::Gmail => gmail(b),
        MailKind::Imap { host, port, secret_prefix } => imap_box(b, host, *port, secret_prefix),
    }
}

pub fn fetch_all(boxes: &[MailCfg]) -> Vec<Mailbox> {
    boxes
        .iter()
        .map(|b| {
            let r = fetch(b);
            if let Err(e) = &r {
                eprintln!("nexus: {} : {e}", b.name);
            }
            Mailbox { name: b.name.clone(), label: b.label.clone(), messages: r.ok() }
        })
        .collect()
}

/// The labels / folders to read; an empty one is not used.
fn groups(b: &MailCfg) -> impl Iterator<Item = (&String, bool)> {
    [(&b.urgent, true), (&b.todo, false)].into_iter().filter(|(name, _)| !name.is_empty())
}

/// "Jane Doe <jane@x.org>" -> "Jane Doe" (falls back to the address).
fn display_name(from: &str) -> String {
    match mailparse::addrparse(from).ok().and_then(|l| l.first().cloned()) {
        Some(mailparse::MailAddr::Single(i)) => i.display_name.unwrap_or(i.addr),
        Some(mailparse::MailAddr::Group(g)) => g.group_name,
        None => from.to_string(),
    }
}

// ---------- Gmail ----------

fn gmail_token() -> Result<String, String> {
    let form = [
        ("grant_type", "refresh_token".to_string()),
        ("client_id", secrets::get("gmail_client_id")?),
        ("client_secret", secrets::get("gmail_client_secret")?),
        ("refresh_token", secrets::get("gmail_refresh_token")?),
    ];
    let v: Value = crate::http::AGENT.post("https://oauth2.googleapis.com/token")
        .send_form(form.iter().map(|(k, v)| (*k, v.as_str())))
        .and_then(|mut r| r.body_mut().read_json())
        .map_err(|e| format!("jeton Gmail refusé : {e}"))?;
    v["access_token"].as_str().map(String::from).ok_or_else(|| "jeton Gmail absent".into())
}

fn gmail_get(token: &str, url: &str) -> Result<Value, String> {
    crate::http::AGENT.get(url)
        .header("Authorization", &format!("Bearer {token}"))
        .call()
        .and_then(|mut r| r.body_mut().read_json())
        .map_err(|e| format!("Gmail : {e}"))
}

fn gmail(b: &MailCfg) -> Result<Vec<Message>, String> {
    let token = gmail_token()?;
    let api = "https://gmail.googleapis.com/gmail/v1/users/me";
    // Label names -> ids.
    let labels = gmail_get(&token, &format!("{api}/labels"))?;
    let id_of = |name: &str| {
        labels["labels"].as_array().and_then(|l| l.iter().find(|x| x["name"] == name)).and_then(|x| x["id"].as_str())
            .map(String::from).ok_or_else(|| format!("libellé Gmail « {name} » introuvable"))
    };
    let mut out = Vec::new();
    for (name, urgent) in groups(b) {
        let list = gmail_get(&token, &format!("{api}/messages?labelIds={}&maxResults={MAX_PER_GROUP}", id_of(name)?))?;
        for m in list["messages"].as_array().into_iter().flatten() {
            let id = m["id"].as_str().unwrap_or_default();
            let msg = gmail_get(&token, &format!(
                "{api}/messages/{id}?format=metadata&metadataHeaders=From&metadataHeaders=Subject"))?;
            let header = |h: &str| {
                msg["payload"]["headers"].as_array().and_then(|hs| hs.iter().find(|x| x["name"] == h))
                    .and_then(|x| x["value"].as_str()).unwrap_or_default().to_string()
            };
            out.push(Message {
                from: display_name(&header("From")),
                subject: header("Subject"),
                urgent,
                url: format!("https://mail.google.com/mail/u/0/#all/{}", msg["threadId"].as_str().unwrap_or(id)),
            });
        }
    }
    Ok(out)
}

// ---------- IMAP ----------

type Session = imap::Session<Box<dyn imap::ImapConnection>>;

fn login(host: &str, port: u16, prefix: &str) -> Result<Session, String> {
    let user = secrets::get(&format!("{prefix}_user"))?;
    let mut pass = secrets::get(&format!("{prefix}_password"))?;
    if host == GMAIL_IMAP {
        pass.retain(|c| !c.is_whitespace()); // Google shows app passwords as "abcd efgh ijkl mnop"
    }
    let client = imap::ClientBuilder::new(host, port).mode(imap::ConnectionMode::Tls).connect()
        .map_err(|e| format!("IMAP {host} : {e}"))?;
    // Login errors carry the server's reply only, never the password.
    client.login(user, pass).map_err(|(e, _)| format!("connexion IMAP refusée : {e}"))
}

#[derive(Serialize)]
pub struct Folder {
    /// Name to send back to the server.
    id: String,
    name: String,
}

/// Folders of a box, for the settings panel.
pub fn folders(host: &str, port: u16, prefix: &str) -> Result<Vec<Folder>, String> {
    let mut s = login(host, port, prefix)?;
    let names = s.list(Some(""), Some("*")).map_err(|e| e.to_string())?;
    let out = names.iter()
        // The `imap` crate does not re-export the attribute type.
        .filter(|n| !n.attributes().iter().any(|a| format!("{a:?}") == "NoSelect"))
        .map(|n| Folder { id: n.name().into(), name: utf7(n.name()) })
        .collect();
    let _ = s.logout();
    Ok(out)
}

/// IMAP folder names are in "modified UTF-7": "&AMA- traiter" -> "À traiter". Unreadable parts are kept as they are.
fn utf7(s: &str) -> String {
    use base64::{alphabet, engine::{general_purpose::{GeneralPurpose, NO_PAD}, Engine}};
    let b64 = GeneralPurpose::new(&alphabet::IMAP_MUTF7, NO_PAD);
    let mut out = String::new();
    let mut rest = s;
    while let Some((before, after)) = rest.split_once('&') {
        out.push_str(before);
        let Some((code, next)) = after.split_once('-') else {
            out.push('&');
            rest = after;
            continue;
        };
        let decoded = b64.decode(code).ok().and_then(|b| {
            String::from_utf16(&b.chunks(2).map(|c| u16::from_be_bytes([c[0], *c.get(1).unwrap_or(&0)])).collect::<Vec<_>>()).ok()
        });
        match decoded {
            _ if code.is_empty() => out.push('&'), // "&-" is a plain &
            Some(d) => out.push_str(&d),
            None => out.push_str(&format!("&{code}-")),
        }
        rest = next;
    }
    out + rest
}

const GMAIL_IMAP: &str = "imap.gmail.com";

fn imap_box(b: &MailCfg, host: &str, port: u16, prefix: &str) -> Result<Vec<Message>, String> {
    let mut s = login(host, port, prefix)?;
    let mut out = Vec::new();
    for (folder, urgent) in groups(b) {
        let mb = s.examine(folder).map_err(|e| format!("dossier « {folder} » : {e}"))?;
        if mb.exists == 0 {
            continue;
        }
        let first = mb.exists.saturating_sub(MAX_PER_GROUP as u32 - 1).max(1);
        let fetches = s.fetch(format!("{first}:*"), "RFC822.HEADER").map_err(|e| e.to_string())?;
        for f in fetches.iter().rev() {
            let Some(raw) = f.header() else { continue };
            let Ok((headers, _)) = mailparse::parse_headers(raw) else { continue };
            use mailparse::MailHeaderMap;
            out.push(Message {
                from: display_name(&headers.get_first_value("From").unwrap_or_default()),
                subject: headers.get_first_value("Subject").unwrap_or_default(),
                urgent,
                url: b.open_url.clone().unwrap_or_default(),
            });
        }
    }
    let _ = s.logout();
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_names() {
        assert_eq!(display_name("Scolarité INSA <scol@example.org>"), "Scolarité INSA");
        assert_eq!(display_name("\"Doe, Jane\" <j@x.org>"), "Doe, Jane");
        assert_eq!(display_name("j@x.org"), "j@x.org");
    }

    #[test]
    fn folder_names() {
        assert_eq!(utf7("&AMA- traiter"), "À traiter");
        assert_eq!(utf7("R&-D/[Gmail]/Messages envoy&AOk-s"), "R&D/[Gmail]/Messages envoyés");
        assert_eq!(utf7("INBOX"), "INBOX");
        assert_eq!(utf7("a & b"), "a & b");
    }

    #[test]
    fn decodes_encoded_words() {
        let raw = b"From: =?UTF-8?B?RMOpcC4gVMOpbMOpY29t?= <a@b.c>\r\nSubject: =?UTF-8?Q?V=C5=93ux_d=E2=80=99=C3=A9change?=\r\n\r\n";
        let (h, _) = mailparse::parse_headers(raw).unwrap();
        use mailparse::MailHeaderMap;
        assert_eq!(display_name(&h.get_first_value("From").unwrap()), "Dép. Télécom");
        assert_eq!(h.get_first_value("Subject").unwrap(), "Vœux d’échange");
    }
}

#[cfg(test)]
mod live {
    /// Real accounts, prints only counts. `cargo test live_mail -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_mail() {
        for b in super::fetch_all(&crate::config::load().mail) {
            match b.messages {
                Some(m) => println!("{}: {} urgent, {} à traiter", b.name, m.iter().filter(|x| x.urgent).count(), m.iter().filter(|x| !x.urgent).count()),
                None => println!("{}: ERREUR", b.name),
            }
        }
    }
}
