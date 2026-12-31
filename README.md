# NEXUS

**Your day at a glance, one shortcut away.** A full-screen glass dashboard for Fedora GNOME that sleeps until you call it.

[![License: MIT](https://img.shields.io/badge/license-MIT-8AB4F8)](LICENSE)
[![Fedora 44](https://img.shields.io/badge/Fedora-44-51A2DA?logo=fedora&logoColor=white)](https://fedoraproject.org/workstation/)
[![Tauri v2](https://img.shields.io/badge/Tauri-v2-24C8DB?logo=tauri&logoColor=white)](https://v2.tauri.app/)
[![Android](https://img.shields.io/badge/Android-8%2B-3DDC84?logo=android&logoColor=white)](#android-app-optional)

![NEXUS showing demo data](docs/screenshot.png)

*Screenshot with demo data.*

![Cards flying in and out when NEXUS opens and closes](docs/demo.gif)

*On open, the cards fly in from the screen edges; on close, they fly back out.*

## Features

- **Clock**: big time, date, 24-hour progress bar, ISO week.
- **App launcher**: a 3×3 grid of your apps with their real theme icons.
- **Command buttons**: open a terminal window running a command in your interactive shell. A button can depend on a path, such as a USB key, and turns on or off live as drives are mounted.
- **Weather** from Open-Meteo, no key needed.
- **Next departures**: search your stop by name in the many cities covered by [Transitous](https://transitous.org/), no account needed. Lyon (TCL) also has real-time data with a free account.
- **Notion**: today's tasks, next exam with a countdown, and a health score ring.
- **Mail**: Gmail and any IMAP box, in tabs, read-only. You choose the folders to show.
- **Claude usage**: 5-hour session and weekly quotas of your Claude plan.
- **Light on resources**: nothing refreshes while the dashboard is hidden. In our measurements it used about 150 MB of RAM and under 0.1 % CPU.
- **Your secrets stay in the GNOME keyring**, never in a file.
- **Optional Android app**: the same summary on your phone, through a relay you host on your own free Cloudflare account. No API key on the phone. See [Android app](#android-app-optional).

Every card is optional: you only see the ones you add.

## Installation (Fedora 44)

Download the `.rpm` from the [latest release](https://github.com/MaXelDev/nexus/releases/latest), then:

```bash
sudo dnf install ./nexus-dashboard-*.x86_64.rpm
```

Then press **Super+²** on an AZERTY keyboard, or **Super+`** on QWERTY (the key above Tab). Press **Escape** to close the dashboard. Launching an app or a command closes it too.

The first time it opens, NEXUS shows its settings, empty. See [First steps](#first-steps).

What the package does for you:

- **Starts NEXUS hidden** in your current session and at every login.
- **Creates the GNOME shortcut** on first start. To use another key, open GNOME Settings → Keyboard → Custom Shortcuts → NEXUS.
- **Works right away** with the clock, the usual Fedora apps and, if Claude Code is installed, its usage.

### Build from source

```bash
sudo dnf install webkit2gtk4.1-devel openssl-devel curl wget file \
  libappindicator-gtk3-devel librsvg2-devel libxdo-devel nodejs npm rpm-build
sudo dnf group install c-development
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh   # Rust via rustup
git clone https://github.com/MaXelDev/nexus && cd nexus
npm install
npm run tauri build    # → src-tauri/target/release/bundle/rpm/
```

Runtime tools are already on Fedora Workstation: `secret-tool` (libsecret), `gtk-launch` (GTK 3) and `xdg-open`. The command buttons use the first terminal found among WezTerm, Ptyxis (the Fedora default), GNOME Console, GNOME Terminal, Konsole, kitty, Alacritty, foot and xterm.

## First steps

No file to edit: everything is set up in the settings panel. It opens by itself the first time, and later from the sliders button next to the clock. The app is in French, so the buttons below are quoted as they appear.

![Settings panel on first start: every service is off](docs/settings.png)

1. Click **Ajouter** (Add) next to a card you want.
2. Fill in what it asks for. A button opens the right website when an account is needed.
3. Click **Enregistrer et tester** (Save and test). The result shows at the bottom of the panel.

Start with the weather: type your city and pick it in the list, or click **Utiliser ma position** to use the location service of GNOME. Done.

| Card | What you need | Effort |
|---|---|---|
| Weather | Nothing, just your city | Seconds |
| Apps, commands | Nothing | Seconds |
| Transport | Nothing, just the name of your stop | Seconds |
| Gmail | A Google app password | A few minutes |
| Other mail (IMAP) | Your mail server, address and password | A few minutes |
| Notion | A free integration token | A few minutes |

Passwords and tokens go straight to the GNOME keyring. The panel can replace them but never shows them again.

### Transport

Type the name of your stop and its city, then pick it in the list. You can keep only some lines.

The times come from [Transitous](https://transitous.org/sources/), a free community service that also uses OpenStreetMap data. Where a network does not share its live data, you see the planned timetable, without delays.

For real-time data in Lyon, choose **Lyon (TCL)** as the network, create a free account on [data.grandlyon.com](https://data.grandlyon.com/), and request access to **"Prochains passages du réseau TCL"**.

### Gmail

1. Turn on [2-Step Verification](https://myaccount.google.com/security) for your Google account.
2. Create an [app password](https://myaccount.google.com/apppasswords) named NEXUS.
3. Click **+ Boîte Gmail**, then save your address and that app password, not your usual one.
4. Choose the labels to show. The inbox is selected to begin with.

Some work, school or protected accounts do not allow app passwords. In that case, see [Gmail through Google Cloud](#gmail-through-google-cloud).

### Other mail (IMAP)

Click **+ Autre boîte mail (IMAP)**, then enter the server and the port (993 in most cases). Save your address and password, then choose the folders. NEXUS opens folders read-only and never marks mail as read. Some providers require an app password here too.

### Notion

1. Create an internal integration at <https://www.notion.so/profile/integrations> and copy its token into **Jeton de l'intégration**.
2. In Notion, open your tasks database, then **•••** → **Connections**, and add your integration.
3. Click **Charger mes bases** and pick your database. NEXUS suggests the columns to use, and you can change them.
4. Optional, **Santé**: the average of a number or formula column over the last 7 days.

### Claude usage

The card reads the token Claude Code already stores in `~/.claude/.credentials.json` and never modifies it. It relies on an **undocumented** endpoint, so it may break; it then shows "Indisponible". The card is hidden when Claude Code is not installed.

## Advanced: the config file

The panel writes `~/.config/nexus/config.toml`, keeps your comments, and saves the previous version as `config.toml.bak`. You can also edit the file by hand: [`config.example.toml`](config.example.toml) documents every key, including the ones the panel does not show (shortcut, logo, wallpaper blur, exact weather position, Android relay). Changes apply the next time the dashboard opens, except `[[apps]]`, which needs a restart of NEXUS.

From a clone of this repository, `scripts/setup-secrets.sh` stores the secrets from a terminal and `scripts/check-secrets.sh` tests each service. Secrets use the attributes `service nexus key <name>`.

### Gmail through Google Cloud

This way needs no app password, opens the exact message on click, and is the one the Android relay uses.

1. In [Google Cloud Console](https://console.cloud.google.com/), create a project and enable the **Gmail API**.
2. Set up the OAuth consent screen as an *External* app in testing mode, and add your address as a test user.
3. Create an OAuth client of type **Desktop app**.
4. In `config.toml`, add a `[[mail]]` box with `kind = "gmail"`, as in the example file.
5. In the settings panel, save the client id and secret, then click **Autoriser dans le navigateur**. NEXUS asks for read-only access.

## Real blur with Blur My Shell

Wayland does not let an app blur what is behind its window, so by default NEXUS draws your current wallpaper, blurred and darkened. For true blur of your open windows:

1. Install the [Blur my Shell](https://extensions.gnome.org/extension/3193/blur-my-shell/) extension.
2. Enable its **Applications** option for NEXUS.
3. Set `wallpaper_blur = false` in the config.

## Extending

- **Add a transport network**: in `src-tauri/src/transport.rs`, write a `fetch_<provider>` function that returns `Vec<Departure>` and add it to the `match` in `fetch`. Then set `provider = "<name>"` in the config.
- **Add a mail provider**: add a variant to `MailKind` in `src-tauri/src/config.rs` and handle it in `src-tauri/src/mail.rs`.

## Android app (optional)

<img src="docs/screenshot-android.png" alt="NEXUS Android showing demo data" width="300" align="right">

> The relay reads the TCL departures, a Notion database with a subject and a status, and Gmail through Google Cloud. The other choices of the PC settings are not available on the phone yet.

A one-screen companion for the phone: Notion, weather, trams, mail counts, Claude usage and three shortcuts, in the same glass style. Every block opens its app: Notion, the weather page, Gmail, Claude, the camera, Bitwarden Authenticator, Google Wallet. It never holds an API key: it talks to **nexus-relay**, a small Cloudflare Worker you deploy on your own free account, and stores a single read-only token.

```
Phone ──(1 revocable token)──▶ nexus-relay (Cloudflare Worker) ──▶ Notion, Gmail, IMAP, TCL, Open-Meteo, Claude quota
NEXUS PC ──(separate write token)──▶ nexus-relay  (sends the Claude quota)
```

- The token is encrypted with a key that never leaves the Android Keystore (StrongBox when available). Only Rust code reads it: the web page never sees it.
- No Google backup, no device-to-device transfer, HTTPS only, no screenshots of the settings screen. Permissions: Internet and camera (to scan the pairing QR), plus network state, which Google ML Kit (the QR reader) requires.
- Data refreshes when the app opens, when it comes back to the foreground, and when you pull down. It never refreshes in the background.
- Design and API: `docs/adr/0004`–`0007`, `docs/relay-api.md`. Mockup: `docs/maquette-android.html`.

<br clear="right">

### 1. Deploy the relay

You need a Cloudflare account (the free plan is enough) and NEXUS PC already configured. The IMAP counts come from another Worker of yours through a service binding: if you have none, delete the `[[services]]` block in `relay/wrangler.toml` first (Gmail counts still work).

```bash
cd relay && npm install && npx wrangler login && npx wrangler deploy && cd ..
scripts/relay-setup.sh      # PC tokens, copies of your keyring secrets, Gmail (labels only), config
```

Then add the relay to `~/.config/nexus/config.toml` and restart NEXUS:

```toml
[relay]
url = "https://nexus-relay.<you>.workers.dev"
```

The phone's buttons are set in an optional `[android]` section (`notion`, `mail`, `claude`, `authenticator`, `wallet`: app package names; `weather_url`: a forecast page; `place`). Re-run `scripts/relay-setup.sh config` after any change.

### 2. Install the APK

Download `nexus-android-v*.apk` from the release and check its SHA-256. Then either:

- **USB**: enable USB debugging on the phone and run `adb install nexus-android-v*.apk`, or
- **File transfer**: copy the APK to the phone, open it, and allow "Install unknown apps" for your file manager when Android asks.

### 3. Pair the phone

1. On the PC, run `nexus --pair`. A QR code appears for 60 seconds.
2. On the phone, open NEXUS → **Réglages**, enter a name for the phone, then tap **Scanner le QR**.

The QR holds a one-time code, not a token: once it is used or expires, it is worthless.

### Lost or stolen phone

On the PC, list the paired phones, then revoke the lost one:

```bash
scripts/relay-revoke.sh                 # list paired phones
scripts/relay-revoke.sh "Galaxy S22"    # revoke it: its token is refused within a minute
```

That is all: the phone only had a read-only token, and no API key ever left Cloudflare. **Réglages → Oublier ce téléphone** does the same from the phone itself (for example before selling it).

### Build the APK yourself

You need JDK 21, the Android SDK (platform 36, build-tools 36) and NDK, and the Rust target `aarch64-linux-android`. `scripts/android-env.sh` assumes a user-level install (JDK in `~/.local/share/jdk`, SDK in `~/Android/Sdk`).

```bash
source scripts/android-env.sh
cd mobile && npx tauri android build --debug --apk --target aarch64   # debug build
scripts/android-release.sh                                            # signed release → dist/
```

`android-release.sh` signs with a key in `~/.config/nexus/android/nexus-release.p12`, whose password is in the GNOME keyring (`service nexus key android_keystore_password`). **Back up both**: without that key, you cannot update the installed app, only uninstall and reinstall it.

## Development

```bash
npm run tauri dev                          # window starts hidden
src-tauri/target/debug/nexus --toggle      # show / hide it
npm run dev                                # browser preview with demo data (no Tauri)
npm test                                   # frontend unit tests
cargo test --manifest-path src-tauri/Cargo.toml
```

## Troubleshooting

- **Blank or invisible window** (some GPU drivers): start NEXUS with `WEBKIT_DISABLE_DMABUF_RENDERER=1 nexus`.
- **A card says "indisponible"**: open the settings and click **Enregistrer et tester** on that service to see the error.
- **Keyring locked**: if you log in automatically, GNOME may not unlock the keyring, and cards that need secrets fail until you unlock it. Use the same password for the session and the keyring, or unlock it in Passwords and Keys (Seahorse).
- **App greyed out in the launcher**: it is not installed. Pick another one in the settings, **Applis** tab.
- **NEXUS shows in Alt+Tab**: GNOME on Wayland may ignore the "skip taskbar" hint.

## Uninstall

```bash
sudo dnf remove nexus-dashboard
rm -rf ~/.config/nexus ~/.local/share/io.github.nexus.dashboard
for k in notion_token gmail_client_id gmail_client_secret gmail_refresh_token \
         gmail_user gmail_password mail_user mail_password grandlyon_user grandlyon_password; do
  secret-tool clear service nexus key "$k"
done
```

Then remove the NEXUS entry in Settings → Keyboard → Custom Shortcuts.

## Contributing

Issues and pull requests are welcome. Keep changes small, keep every card optional, and never put personal values or secrets in the repository. Run `npm test` and `cargo test` before opening a pull request.

## License

[MIT](LICENSE)

---

### En bref (français)

NEXUS est un tableau de bord plein écran pour Fedora GNOME (Wayland). Il reste caché et s'affiche avec un raccourci (Super+², la touche au-dessus de Tab, créé automatiquement).

Il regroupe l'horloge, vos applications, des boutons de commandes, la météo, les prochains passages des transports, Notion, vos mails Gmail et IMAP, et votre quota Claude.

Les secrets restent dans le trousseau GNOME, et tout se règle dans l'application, sans fichier à modifier. Installation : `sudo dnf install ./nexus-dashboard-*.rpm`, puis Super+² : les réglages s'ouvrent au premier lancement.

Une appli Android (APK) optionnelle affiche le même résumé sur le téléphone via un relais Cloudflare personnel : aucune clé d'API sur le téléphone, un seul jeton en lecture seule, révocable avec `scripts/relay-revoke.sh` en cas de perte (voir « Android app »).
