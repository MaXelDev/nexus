# Changelog

## [Unreleased]

## [1.3.0] — 2026-12-31

- First start: the dashboard opens on empty settings with a short welcome, and each service explains its steps and links to the right website. The weather only asks for your city, or uses the GNOME location service when you click the button.
- Transport in many cities, without an account: search your stop by name (Transitous, planned timetable where no live data is shared). TCL stops can be searched by name too.
- Notion: pick your database and its columns from lists. The subject, the exam and the status are now optional, and the status can be a checkbox.
- Gmail with an app password, and mail folders picked from a list. Boxes set up with Google Cloud keep working.
- Command buttons open your own terminal (WezTerm first, then Ptyxis, GNOME Console and others) instead of requiring WezTerm.
- A fresh install only shows the stock apps that are installed. The command card is hidden when there is no command.
- Settings panel (sliders button next to the clock): connect and test weather, transport, Notion and mail, choose the app tiles and edit the command buttons without touching `config.toml` by hand. Your comments in the file are kept, and the previous version is saved as `config.toml.bak`. Secrets go straight to the GNOME keyring and are never shown again.

## [1.2.2] — 2026-12-29

- The package is now called `nexus-dashboard`. Fedora ships an unrelated `nexus` package (a scientific data format), and `dnf upgrade` replaced NEXUS with it. The command stays `nexus`, and your settings, keyring entries and shortcut are kept.
- Installing this version removes the old `nexus` package, whether it is NEXUS 1.2.1 or older or Fedora's (Tauri cannot limit this to some versions).

## [1.2.1] — 2026-12-25

- The GNOME shortcut really is created only once: deleting it in Settings now sticks.
- Relay: the 7-day health window no longer shifts by a day around clock changes (needs a relay redeploy).
- IMAP library updated, so NEXUS keeps building with future Rust versions.
- The config is no longer re-read when the Claude quota hasn't changed.

## [1.2.0] — 2026-11-16

- Optional Android companion app and its Cloudflare relay (`relay/`, `mobile/`, README "Android app"). The phone holds no API key, only a revocable read-only token.
- With a `[relay]` section, NEXUS PC sends the Claude quota to the relay, and `nexus --pair` shows a one-time pairing QR for 60 s.
- Every network call now times out after 15 s.

## [1.1.0] — 2026-11-15

- Installing the `.rpm` is now enough: it starts NEXUS in the open session and at every login, and NEXUS creates its GNOME shortcut (Super + the key above Tab) on first start.
- Works without a config file: stock Fedora apps in the launcher.
- The blurred background follows wallpaper changes without a restart.

## [1.0.0] — 2026-11-15

First release.

- Full-screen glass dashboard for Fedora GNOME (Wayland), hidden at login, toggled with `nexus --toggle` (bind it to a GNOME shortcut such as Super+D).
- Open/close animation; Escape closes; launching an app or command closes the dashboard.
- Cards: clock with 24-hour bar and ISO week, app launcher with theme icons, WezTerm command buttons (path-dependent buttons follow mount events), weather (Open-Meteo), TCL real-time departures (Lyon), Notion tasks / next exam / health score, Gmail and IMAP mail (read-only), Claude plan usage.
- No refresh while hidden; last values cached and shown instantly on open.
- Secrets in the GNOME keyring only (`scripts/setup-secrets.sh`, `scripts/check-secrets.sh`, `scripts/gmail-auth.py`).
- Everything personal lives in `~/.config/nexus/config.toml`; every card is optional.
