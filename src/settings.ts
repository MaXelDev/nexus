// Settings panel: services, app tiles and command buttons. Works on a draft of config.toml's sections;
// the backend writes them back with comments kept. Secrets are write-only: typed here, stored in the
// GNOME keyring, never sent back to the page.
import { invoke } from "@tauri-apps/api/core";
import { esc, notionId, pad } from "./format";
import { ICON, svg } from "./icons";

type Obj = Record<string, any>;
type Installed = { id: string; name: string };
type Place = { name: string; detail: string; latitude: number; longitude: number };
type Stop = { name: string; detail: string; id: string; ids: number[] };
type Prop = { name: string; kind: string; options: string[] };
type Base = { id: string; title: string; props: Prop[] };
type Folder = { id: string; name: string };
type Kind = "text" | "id" | "number" | "list" | "numbers";
type Field = [key: string, label: string, kind?: Kind, hint?: string];

const root = document.getElementById("settings")!;
const panel = root.querySelector<HTMLElement>(".st-panel")!;
const TABS = { services: "Services", apps: "Applis", commands: "Commandes" };

let hooks = { saved: () => {}, closeDashboard: async () => {} };
let tab: keyof typeof TABS = "services";
let draft: Obj = {};
let dirty = new Set<string>(); // top-level sections changed since the last save
let installed: Installed[] = [];
let present: Record<string, boolean> = {};
let places: Place[] = [];
let stops: Stop[] = [];
let bases: Base[] | null = null; // Notion databases, once loaded
let folders: Record<string, Folder[]> = {}; // IMAP folders by secret prefix, once loaded
let status = "";
let failed = false;
let confirmClose = false;
let fresh = false; // first start: show the welcome text

const get = (path: string) => path.split(".").reduce<any>((o, k) => o?.[k], draft);
function set(path: string, value: unknown) {
  const keys = path.split(".");
  const last = keys.pop()!;
  keys.reduce<any>((o, k) => (o[k] ??= {}), draft)[last] = value;
  dirty.add(path.split(".")[0]);
  confirmClose = false;
}
function say(text: string, error = false) {
  status = text;
  failed = error;
  const el = panel.querySelector("#st-status");
  if (el) { el.textContent = text; el.classList.toggle("bad", error); }
}

// ---------- fields ----------

const show = (v: unknown) => (v == null ? "" : Array.isArray(v) ? v.join(", ") : String(v));
/** What goes in the draft for a typed text; null = key removed from the file. */
function parse(kind: Kind, text: string) {
  const items = text.split(",").map((s) => s.trim()).filter(Boolean);
  if (kind === "list") return items;
  if (kind === "numbers") return items.map(Number);
  if (!text.trim()) return null;
  if (kind === "number") return Number(text.trim().replace(",", "."));
  return kind === "id" ? notionId(text) : text;
}
const input = (base: string, [key, label, kind = "text", hint = ""]: Field) => `
  <label class="st-field"><span>${label}</span>
    <input class="nx-pill" data-path="${base}.${key}" data-kind="${kind}" value="${esc(show(get(`${base}.${key}`)))}" placeholder="${esc(hint)}" spellcheck="false" autocomplete="off"></label>`;
const inputs = (base: string, fields: Field[]) => `<div class="st-fields">${fields.map((f) => input(base, f)).join("")}</div>`;
const btn = (act: string, label: string, arg: string | number = "", cls = "") =>
  `<button class="nx-pill nx-btn st-btn ${cls}" type="button" data-act="${act}" data-arg="${esc(arg)}">${label}</button>`;

/** A drop-down writing `path`. The saved value stays in the list even when it is not offered any more. */
function pick(path: string, label: string, options: [value: string, label: string][], none = "") {
  const now = String(get(path) ?? "");
  const all: typeof options = [...(none || !now ? [["", none || "Choisir…"] as [string, string]] : []), ...options];
  if (!all.some(([v]) => v === now)) all.push([now, now]);
  return `<label class="st-field"><span>${label}</span><select class="nx-pill" data-pick="${path}">${all.map(([v, l]) => `<option value="${esc(v)}"${v === now ? " selected" : ""}>${esc(l)}</option>`).join("")}</select></label>`;
}

const secret = (key: string, label: string) => `
  <div class="st-field"><span><span class="dot ${present[key] ? "ok" : "off"}"></span>${label} · ${present[key] ? "enregistré" : "absent"}</span>
    <div class="st-line"><input class="nx-pill" type="password" data-secret="${esc(key)}" aria-label="${esc(label)}" placeholder="${present[key] ? "Remplacer…" : "Coller ici"}" autocomplete="off">
    ${btn("secret", "Enregistrer", key)}</div></div>`;

// ---------- pages ----------

const GMAIL = "imap.gmail.com";
const TASKS: Field[] = [
  ["database", "Base des tâches (lien ou identifiant)", "id", "https://www.notion.so/…"],
  ["title", "Propriété du titre"], ["subject", "Propriété de la matière"], ["date", "Propriété de la date"],
  ["status", "Propriété du statut"], ["done_value", "Statut « fait »"], ["exam_value", "Matière qui marque un examen"],
];
const HEALTH: Field[] = [
  ["database", "Base du bilan (lien ou identifiant)", "id", "https://www.notion.so/…"],
  ["score", "Propriété du score"], ["date", "Propriété de la date"],
  ["filter_property", "Propriété à filtrer"], ["filter_value", "Valeur à garder"],
];
/** New sections start empty, except for generic names that are only a starting point. */
const NEW: Record<string, () => Obj> = {
  weather: () => ({}),
  transport: () => ({ provider: "transitous" }),
  notion: () => ({ tasks: { database: "", title: "", subject: "", date: "", status: "", done_value: "", exam_value: "" } }),
  "notion.health": () => ({ database: "", score: "", date: "", filter_property: "", filter_value: "" }),
  gmail: () => ({ name: "Gmail", label: "Gmail", kind: "imap", host: GMAIL, port: 993, secret_prefix: "gmail", urgent: "", todo: "INBOX", open_url: "https://mail.google.com/" }),
  imap: () => ({ name: "Mail", label: "", kind: "imap", host: "", port: 993, secret_prefix: "mail", urgent: "", todo: "INBOX" }),
};

/** What to do, in order, and the page where it happens. */
const help = (steps: string, url: string, label: string) => `<p class="muted">${steps}</p><div class="st-line">${btn("link", label, url)}</div>`;

const block = (title: string, on: boolean, path: string, body: () => string, test = "") => `
  <section class="nx-pill st-block" data-block="${path}"><div class="head"><h3>${title}</h3><div class="aside st-line">
    ${on ? `${test}${btn("remove", "Retirer", path)}` : btn("add", "Ajouter", path)}</div></div>${on ? body() : ""}</section>`;
const test = (service: string, index = 0) => btn("test", "Enregistrer et tester", `${service}.${index}`);

const props = (base: string, kinds: string[]): [string, string][] => {
  const id = String(get(`${base}.database`) ?? "").replace(/-/g, "");
  return (bases?.find((b) => b.id === id)?.props ?? []).filter((p) => kinds.includes(p.kind)).map((p) => [p.name, p.name]);
};
const values = (base: string, prop: string): [string, string][] => {
  const id = String(get(`${base}.database`) ?? "").replace(/-/g, "");
  return (bases?.find((b) => b.id === id)?.props.find((p) => p.name === get(`${base}.${prop}`))?.options ?? []).map((o) => [o, o]);
};
const base = (path: string, label: string) => pick(`${path}.database`, label, bases!.map((b) => [b.id, b.title]));

function notionTasks() {
  const t = "notion.tasks";
  if (!bases) return get(`${t}.database`) ? inputs(t, TASKS) : "";
  if (!bases.length) return `<p class="muted">Aucune base trouvée : ajoute l'intégration à ta base dans Notion (étape 2), puis recharge.</p>`;
  const more = !get(`${t}.database`) ? "" : `
    ${pick(`${t}.title`, "Nom de la tâche", props(t, ["title", "rich_text"]))}${pick(`${t}.date`, "Date", props(t, ["date"]))}
    ${pick(`${t}.status`, "Fait ou non", props(t, ["status", "select", "checkbox"]), "Non utilisé")}
    ${values(t, "status").length ? pick(`${t}.done_value`, "Valeur qui veut dire « fait »", values(t, "status")) : ""}
    ${pick(`${t}.subject`, "Catégorie ou matière", props(t, ["select"]), "Non utilisée")}
    ${values(t, "subject").length ? pick(`${t}.exam_value`, "Catégorie des examens (compte à rebours)", values(t, "subject"), "Aucune") : ""}`;
  return `<div class="st-fields">${base(t, "Base des tâches")}${more}</div>`;
}
function notionHealth() {
  const h = "notion.health";
  if (!bases?.length) return get(`${h}.database`) ? inputs(h, HEALTH) : `<p class="muted">Charge d'abord tes bases.</p>`;
  return `<div class="st-fields">${base(h, "Base du bilan")}${!get(`${h}.database`) ? "" : `
    ${pick(`${h}.score`, "Score", props(h, ["number", "formula"]))}${pick(`${h}.date`, "Date", props(h, ["date"]))}
    ${pick(`${h}.filter_property`, "Colonne à filtrer", props(h, ["select"]))}${pick(`${h}.filter_value`, "Valeur à garder", values(h, "filter_property"))}`}</div>`;
}
/** Sensible columns for a database just picked, so that most people have nothing else to choose. */
function guess() {
  const t = "notion.tasks";
  const first = (...kinds: string[]) => kinds.map((k) => props(t, [k])[0]?.[0]).find(Boolean) ?? "";
  set(`${t}.title`, first("title")); set(`${t}.date`, first("date")); set(`${t}.status`, first("status", "checkbox"));
  set(`${t}.subject`, ""); set(`${t}.exam_value`, "");
  guessDone();
}
function guessDone() {
  const done = values("notion.tasks", "status").map(([v]) => v);
  set("notion.tasks.done_value", done.find((v) => /termin|fait|done|complet/i.test(v)) ?? "");
}

function transport() {
  const tcl = (draft.transport.provider ?? "tcl") === "tcl";
  const chosen = draft.transport.stop_id || draft.transport.stop_ids?.length;
  return `
    ${pick("transport.provider", "Réseau", [["transitous", "Toutes les villes : horaires, sans compte"], ["tcl", "Lyon (TCL) : temps réel, avec un compte gratuit"]])}
    ${tcl ? help("1. Crée un compte gratuit. 2. Demande l'accès aux « Prochains passages du réseau TCL ». 3. Colle ton compte ici.", "https://data.grandlyon.com/", "Ouvrir data.grandlyon.com") + secret("grandlyon_user", "Compte data.grandlyon.com") + secret("grandlyon_password", "Mot de passe") : ""}
    <div class="st-field"><span>${chosen ? `Arrêt choisi : ${esc(draft.transport.stop_name || "sans nom")}. En chercher un autre` : "Chercher un arrêt"}</span><div class="st-line"><input class="nx-pill" id="st-stop" placeholder="${tcl ? "Nom de l'arrêt" : "Nom de l'arrêt et ville"}" aria-label="Arrêt">${btn("stop", "Chercher")}</div></div>
    ${stops.map((p, i) => btn("stopat", `${esc(p.name)} <span class="muted">${esc(p.detail)}</span>`, i)).join("")}
    ${chosen ? inputs("transport", [["stop_name", "Nom affiché"], ["lines", "Lignes à garder (vide = toutes)", "list", "T1, T4"]]) : ""}
    ${tcl ? "" : `<div class="st-line">${btn("link", "Données : Transitous et OpenStreetMap", "https://transitous.org/sources/")}</div>`}`;
}

function mailbox(b: Obj, i: number) {
  const at = `mail.${i}`;
  const names: Field[] = [["name", "Nom de l'onglet"], ["label", "Légende"]];
  if (b.kind === "gmail") return `${inputs(at, [...names, ["urgent", "Libellé urgent"], ["todo", "Libellé à traiter"]])}
    ${secret("gmail_client_id", "Client OAuth : identifiant")}${secret("gmail_client_secret", "Client OAuth : secret")}
    <div class="st-line"><span class="muted"><span class="dot ${present.gmail_refresh_token ? "ok" : "off"}"></span> Autorisation Google : ${present.gmail_refresh_token ? "donnée" : "à donner"}</span>${btn("gmail", "Autoriser dans le navigateur")}</div>`;
  const p = String(b.secret_prefix ?? "");
  const google = b.host === GMAIL;
  const list = folders[p]?.map((f): [string, string] => [f.id, f.name]);
  return `
    ${google ? help("1. Active la validation en deux étapes de ton compte Google. 2. Crée un mot de passe d'application nommé NEXUS. 3. Colle ici ton adresse, puis ce mot de passe (pas celui de ton compte).", "https://myaccount.google.com/apppasswords", "Créer le mot de passe d'application")
      : inputs(at, [["host", "Serveur IMAP", "text", "imap.example.org"], ["port", "Port (TLS)", "number"], ["open_url", "Webmail ouvert au clic", "text", "https://…"], ["secret_prefix", "Préfixe dans le trousseau"]])}
    ${p ? secret(`${p}_user`, google ? "Adresse Gmail" : "Identifiant") + secret(`${p}_password`, google ? "Mot de passe d'application" : "Mot de passe") : ""}
    ${inputs(at, names)}
    ${list ? `<div class="st-fields">${pick(`${at}.todo`, "Mails à afficher", list, "Aucun")}${pick(`${at}.urgent`, "Mails urgents (facultatif)", list, "Aucun")}</div>`
      : `${inputs(at, [["todo", "Dossier à afficher", "text", "INBOX"], ["urgent", "Dossier urgent (facultatif)"]])}${p && present[`${p}_password`] ? `<div class="st-line">${btn("folders", "Choisir dans mes dossiers", i)}</div>` : ""}`}`;
}

function services() {
  const boxes = (draft.mail ?? []) as Obj[];
  return [
    fresh ? `<section class="nx-pill st-block"><h3>Bienvenue dans NEXUS</h3>
      <p class="muted">Clique sur « Ajouter » à côté de ce que tu veux voir, puis sur « Enregistrer et tester ». Tout est facultatif, et le bouton de réglages à côté de l'heure ramène ici quand tu veux. La météo et les transports marchent sans compte.</p></section>` : "",
    block("Météo", !!draft.weather, "weather", () => `
      <div class="st-field"><span>Chercher une ville</span><div class="st-line"><input class="nx-pill" id="st-city" placeholder="Nom de ta ville" aria-label="Ville">${btn("city", "Chercher")}${btn("locate", "Utiliser ma position")}</div></div>
      ${places.map((p, i) => btn("place", `${esc(p.name)} <span class="muted">${esc(p.detail)}</span>`, i)).join("")}
      ${draft.weather.latitude == null ? "" : inputs("weather", [["place", "Nom affiché"]])}`, test("weather")),
    block("Transports", !!draft.transport, "transport", transport, test("transport")),
    block("Notion", !!draft.notion, "notion", () => `
      ${help("1. Crée une intégration interne et colle son jeton ici. 2. Dans Notion, sur ta base : menu •••, puis Connexions, puis ajoute l'intégration. 3. Charge tes bases et choisis la bonne.", "https://www.notion.so/profile/integrations", "Ouvrir les intégrations Notion")}
      ${secret("notion_token", "Jeton de l'intégration")}
      ${present.notion_token ? `<div class="st-line">${btn("bases", bases ? "Recharger mes bases" : "Charger mes bases")}</div>` : ""}
      ${notionTasks()}
      ${block("Santé (facultatif)", !!draft.notion.health, "notion.health", notionHealth)}`, test("notion")),
    ...boxes.map((b, i) => block(`Mail · ${esc(b.name ?? "")}`, true, `mail.${i}`, () => mailbox(b, i), test("mail", i))),
    `<div class="st-line">${btn("add", "+ Boîte Gmail", "gmail")}${btn("add", "+ Autre boîte mail (IMAP)", "imap")}</div>`,
  ].join("");
}

const moves = (list: string, i: number, n: number) => `
  <div class="st-line aside">
    <button class="nx-pill nx-btn st-btn" type="button" data-act="move" data-arg="${list}.${i}.-1" aria-label="Monter"${i ? "" : " disabled"}>↑</button>
    <button class="nx-pill nx-btn st-btn" type="button" data-act="move" data-arg="${list}.${i}.1" aria-label="Descendre"${i < n - 1 ? "" : " disabled"}>↓</button>
    ${btn("remove", "Retirer", `${list}.${i}`)}</div>`;

function apps() {
  const list = (draft.apps ?? []) as Obj[];
  return list.map((a, i) => {
    const known = installed.some((x) => x.id === a.desktop);
    const options = [
      ...(known ? [] : [`<option value="${esc(a.desktop ?? "")}" selected>${a.desktop ? `${esc(a.desktop)} (introuvable)` : "Choisir une appli…"}</option>`]),
      ...installed.map((x) => `<option value="${esc(x.id)}"${x.id === a.desktop ? " selected" : ""}>${esc(x.name)}</option>`),
    ].join("");
    return `<div class="nx-pill st-row"><select class="nx-pill" data-app="${i}" aria-label="Appli ${i + 1}">${options}</select>
      <input class="nx-pill" data-path="apps.${i}.name" data-kind="text" value="${esc(a.name ?? "")}" placeholder="Nom affiché" aria-label="Nom affiché">${moves("apps", i, list.length)}</div>`;
  }).join("") + btn("new", "+ Ajouter une appli", "apps");
}

function commands() {
  const list = (draft.commands ?? []) as Obj[];
  return `<p class="muted">Chaque bouton ouvre ton terminal et lance la commande dans ton shell (alias compris).</p>` + list.map((c, i) => `
    <section class="nx-pill st-block"><div class="head"><h3>${esc(c.label || "Nouvelle commande")}</h3>${moves("commands", i, list.length)}</div>
    ${inputs(`commands.${i}`, [["label", "Nom"], ["subtitle", "Sous-titre"], ["command", "Commande", "text", "sudo dnf upgrade"], ["cwd", "Dossier de départ", "text", "~"],
      ["requires_path", "Actif seulement si ce chemin existe"], ["subtitle_unavailable", "Sous-titre si absent"]])}</section>`).join("") + btn("new", "+ Ajouter une commande", "commands");
}

function render() {
  const top = panel.querySelector(".st-body")?.scrollTop ?? 0;
  panel.innerHTML = `
    <div class="head">${svg(ICON.sliders)}<h2 id="st-title">Réglages</h2>
      <div class="tabs" role="tablist">${Object.entries(TABS).map(([k, v]) => `<button class="nx-btn tab" type="button" role="tab" aria-selected="${k === tab}" data-act="tab" data-arg="${k}">${v}</button>`).join("")}</div></div>
    <div class="st-body">${{ services, apps, commands }[tab]()}</div>
    <div class="st-line st-foot"><span id="st-status" role="status" class="${failed ? "bad" : ""}">${esc(status)}</span>${btn("close", "Fermer")}${btn("save", "Enregistrer", "", "main")}</div>`;
  panel.querySelector(".st-body")!.scrollTop = top;
}

// ---------- actions ----------

async function refreshSecrets() {
  const boxes = ((draft.mail ?? []) as Obj[]).filter((b) => b.kind === "imap" && b.secret_prefix);
  const keys = ["notion_token", "gmail_client_id", "gmail_client_secret", "gmail_refresh_token", "grandlyon_user", "grandlyon_password",
    ...boxes.flatMap((b) => [`${b.secret_prefix}_user`, `${b.secret_prefix}_password`])];
  const found = await invoke<boolean[]>("secrets_present", { keys });
  present = Object.fromEntries(keys.map((k, i) => [k, found[i]]));
}

async function save() {
  if (draft.weather && (draft.weather.latitude == null || draft.weather.longitude == null)) throw "Météo : cherche ta ville, puis choisis-la dans la liste.";
  const { notion, transport } = draft;
  if (transport && !transport.stop_id && !transport.stop_ids?.length) throw "Transports : cherche ton arrêt, puis choisis-le dans la liste.";
  if (notion && !(notion.tasks?.database && notion.tasks.title && notion.tasks.date)) throw "Notion : choisis ta base des tâches, avec un nom et une date.";
  if (notion?.health && !["database", "score", "date", "filter_property", "filter_value"].every((k) => notion.health[k])) throw "Notion, santé : il manque une colonne.";
  if (dirty.size) {
    const sections = Object.fromEntries([...dirty].map((k) => [k, draft[k] ?? null]));
    draft = await invoke<Obj>("settings_save", { sections });
    dirty.clear();
    hooks.saved();
  }
  say("Enregistré.");
}

const isoDate = (d: Date) => `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;

const ACTIONS: Record<string, (arg: string) => unknown> = {
  tab(arg) { tab = arg as typeof tab; say(""); },
  close: () => closeSettings(),
  save,
  add(arg) {
    say("");
    if (arg === "gmail" || arg === "imap") {
      const boxes: Obj[] = (draft.mail ??= []);
      const box = NEW[arg]();
      // Two boxes with the same prefix would overwrite each other's password.
      for (let n = 2; box.secret_prefix && boxes.some((b) => b.secret_prefix === box.secret_prefix); n++) box.secret_prefix = `mail${n}`;
      added = `mail.${boxes.length}`;
      set(added, box);
    } else {
      added = arg;
      set(arg, NEW[arg]());
    }
  },
  new(list) { set(`${list}.${(draft[list] ??= []).length}`, list === "apps" ? { name: "", desktop: "" } : { label: "", command: "" }); },
  remove(arg) {
    say("");
    const [list, i] = arg.split(".");
    if (Array.isArray(draft[list])) { draft[list].splice(Number(i), 1); dirty.add(list); } else set(arg, null);
  },
  move(arg) {
    const [list, i, by] = arg.split(".");
    const [e] = draft[list].splice(Number(i), 1);
    draft[list].splice(Number(i) + Number(by), 0, e);
    dirty.add(list);
  },
  async city() {
    const name = panel.querySelector<HTMLInputElement>("#st-city")!.value.trim();
    if (!name) return;
    places = await invoke<Place[]>("find_place", { name });
    say(places.length ? "Choisis la bonne ville." : "Aucune ville trouvée.", !places.length);
  },
  async locate() {
    say("Recherche de ta position…");
    const p = await invoke<{ latitude: number; longitude: number; accuracy: number }>("locate");
    set("weather.place", "Ma position"); set("weather.latitude", p.latitude); set("weather.longitude", p.longitude);
    places = [];
    say(`Position trouvée, à ${p.accuracy} km près. Si la météo semble fausse, cherche plutôt ta ville.`);
  },
  place(arg) {
    const p = places[Number(arg)];
    set("weather.place", p.name); set("weather.latitude", p.latitude); set("weather.longitude", p.longitude);
    places = [];
    say("");
  },
  async stop() {
    const name = panel.querySelector<HTMLInputElement>("#st-stop")!.value.trim();
    if (!name) return;
    say("Recherche de l'arrêt…");
    stops = await invoke<Stop[]>("find_stops", { provider: draft.transport.provider ?? "tcl", name });
    say(stops.length ? "Choisis le bon arrêt." : "Aucun arrêt trouvé.", !stops.length);
  },
  stopat(arg) {
    const p = stops[Number(arg)];
    set("transport.stop_name", p.name); set("transport.stop_id", p.id || null); set("transport.stop_ids", p.ids.length ? p.ids : null);
    set("transport.lines", []);
    stops = [];
    say("");
  },
  async bases() {
    say("Lecture de tes bases…");
    bases = await invoke<Base[]>("notion_databases");
    say(bases.length ? "Choisis ta base." : "Aucune base partagée avec l'intégration.", !bases.length);
  },
  async folders(arg) {
    const b = draft.mail[Number(arg)];
    say("Connexion à la boîte…");
    folders[b.secret_prefix] = await invoke<Folder[]>("mail_folders", { host: b.host, port: b.port ?? 993, prefix: b.secret_prefix });
    say("Boîte connectée : choisis les dossiers à afficher.");
  },
  async secret(key) {
    const el = [...panel.querySelectorAll<HTMLInputElement>("[data-secret]")].find((x) => x.dataset.secret === key)!;
    const value = el.value;
    el.value = "";
    await invoke("secret_set", { key, value });
    await refreshSecrets();
    say("Enregistré dans le trousseau.");
    // The last secret of a service is in: go on by itself.
    if (key === "notion_token") await ACTIONS.bases("");
    const i = ((draft.mail ?? []) as Obj[]).findIndex((b) => b.kind === "imap" && key === `${b.secret_prefix}_password`);
    if (i >= 0 && draft.mail[i].host && present[`${draft.mail[i].secret_prefix}_user`]) await ACTIONS.folders(String(i));
  },
  async link(url) {
    await invoke("open_url", { url });
    hooks.closeDashboard(); // same reason as `gmail`; the panel keeps what was typed
  },
  async gmail() {
    // The dashboard stays above every window: leave, or the browser would be hidden behind it.
    const done = invoke("gmail_connect");
    hooks.closeDashboard();
    await done;
    await refreshSecrets();
    say("Gmail autorisé.");
  },
  async test(arg) {
    const [service, index] = arg.split(".");
    await save();
    say("Test en cours…");
    const now = new Date();
    const since = new Date(now.getFullYear(), now.getMonth(), now.getDate() - 7);
    say(`✓ ${await invoke<string>("service_test", { service, index: Number(index), today: isoDate(now), since: isoDate(since) })}`);
  },
};

let busy = false;
let added = ""; // block to show after an "add"
panel.addEventListener("click", async (e) => {
  const b = (e.target as HTMLElement).closest<HTMLElement>("[data-act]");
  if (!b || busy) return;
  busy = true;
  try { await ACTIONS[b.dataset.act!](b.dataset.arg!); } catch (err) { say(String(err), true); } finally { busy = false; }
  if (!settingsOpen()) return;
  render();
  if (b.dataset.act === "add") panel.querySelector(`[data-block="${added}"]`)?.scrollIntoView({ block: "start" });
});
panel.addEventListener("input", (e) => {
  const el = e.target as HTMLInputElement;
  if (el.dataset.path) set(el.dataset.path, parse(el.dataset.kind as Kind, el.value));
});
panel.addEventListener("keydown", (e) => {
  const el = e.target as HTMLElement;
  if (e.key === "Enter" && el.matches(".st-line input")) el.parentElement!.querySelector<HTMLElement>("[data-act]")?.click();
});
panel.addEventListener("change", (e) => {
  const el = e.target as HTMLSelectElement;
  const path = el.dataset.pick;
  if (path) {
    set(path, el.value);
    if (path === "notion.tasks.database") guess();
    if (path === "notion.tasks.status") guessDone();
    if (path === "transport.provider") { set("transport.stop_id", null); set("transport.stop_ids", null); set("transport.stop_name", null); stops = []; }
    return render();
  }
  if (!el.dataset.app) return;
  const app = installed.find((x) => x.id === el.value);
  const base = `apps.${el.dataset.app}`;
  const old = installed.find((x) => x.id === get(`${base}.desktop`))?.name;
  set(`${base}.desktop`, el.value);
  // Keep a name the user typed; follow the picker otherwise.
  if (app && (!get(`${base}.name`) || get(`${base}.name`) === old)) set(`${base}.name`, app.name);
  render();
});

export const settingsOpen = () => !root.hidden;

export function closeSettings() {
  if (dirty.size && !confirmClose) {
    confirmClose = true;
    say("Modifications non enregistrées : ferme encore une fois pour les abandonner.", true);
    return;
  }
  root.hidden = true;
  panel.innerHTML = "";
}

export async function openSettings(first = false) {
  if (settingsOpen()) return;
  fresh = first;
  if (first) tab = "services";
  root.hidden = false;
  dirty.clear();
  places = [];
  stops = [];
  bases = null;
  folders = {};
  confirmClose = false;
  say("");
  try {
    draft = await invoke<Obj>("settings_load");
    render();
    installed = await invoke<Installed[]>("installed_apps");
    await refreshSecrets();
  } catch (err) {
    draft = {};
    say(String(err), true);
  }
  render();
}

export function initSettings(h: typeof hooks) {
  hooks = h;
}
