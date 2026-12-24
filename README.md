<p align="center"><img src="logo.png" width="160" alt="Chronicle"></p>

# Chronicle

Chronicle is a desktop app for backing up your PC game saves, built around a timeline:
every game shows its backup history, what changed since the last backup, and when the
next automatic backup will run.

It is built with Tauri 2 and Svelte 5. Scanning, backup, restore and cloud sync are
handled by the engine of [Ludusavi](https://github.com/mtkennerly/ludusavi), used as a
library, and game save locations come from the
[Ludusavi manifest](https://github.com/mtkennerly/ludusavi-manifest), compiled from
[PCGamingWiki](https://www.pcgamingwiki.com). Chronicle reads and writes the same
`config.yaml` and the same backup format, so it works side by side with the `ludusavi`
command line and any timer that runs it.

![Chronicle](capture.png)

## Platforms

- **Linux**: the main platform, used daily. Automatic backups use a systemd user timer,
  `chronicle-backup.timer`, that runs `chronicle backup --scheduled` without a window
  (`chronicle backup` alone backs up everything at once). If you already have a timer named
  `ludusavi-backup.timer`, Chronicle uses that one instead. Unrecognized games are searched
  for in Wine and Proton prefixes.
- **Windows**: builds and runs (portable `.exe` or installer from the
  [nightly release](../../releases/tag/nightly)), but is still being tested. Automatic
  backups use a task named "Chronicle backup" in the Task Scheduler. Unrecognized
  games are searched for in `AppData\LocalLow`, `Documents\My Games` and `Saved Games`.
  Microsoft Edge WebView2 is required; it ships with Windows 10 and 11.
  On first launch, Windows may show "Windows protected your PC". This is not a crash or a
  virus alert: Chronicle is a free personal project and is not signed. Click **More info**,
  then **Run anyway**.
- **macOS**: should build, never tested. No automatic backup yet.

## Features

- **Automatic backup**: on by default, every hour, even when the window is closed. Choose
  another interval (5 minutes to 30 days) or turn it off in Settings; each game can also
  have its own interval, or be left out, on its page.
- **Live changes**: while Chronicle is open or in the tray, it watches the save folders. A
  game shows up as changed within seconds, and is backed up once it has stopped writing for
  3 minutes, if its interval since the latest backup is over.
- **Light**: the timer only checks the games found on this PC; the whole database is searched
  for new games once a day, and each time Chronicle starts.
- **Games grouped by state**: to back up (changed or new), up to date, backed up but
  missing from this PC, disabled.
- **Game page**: banner, history as a timeline (including the next scheduled backup),
  files changed since the last backup, save locations.
- **Restore** from any point in the history, with a preview of the files that will be
  replaced before you confirm.
- **Back up now** for one game, or every changed game at once.
- **Unrecognized games**: Chronicle looks through Wine and Proton prefixes (your sources,
  Steam's `compatdata`, Hydra and Heroic prefixes) for save folders that no known game
  claims, names them, and adds them as custom games in one click. Useful for games too
  recent or too small to be in the manifest yet.
- **Metadata providers**, in an order you choose: Steam, Heroic and Lutris libraries
  (local), IGDB, GOG, SteamGridDB and VNDB. They name and illustrate games, including
  unrecognized ones; they never decide where saves are.
- **Editable settings**, saved to `config.yaml` (the previous file is kept as
  `config.yaml.ui-bak`): language, backup and restore folders, format and compression,
  retention (presets or custom, per game too), sources, redirects, filters, rclone cloud
  sync, secondary manifests.
- **Custom games**: new games or additions to known ones (paths, Wine prefixes, registry,
  aliases, own retention).
- **Themes**: Chronicle, Catppuccin Mocha and Latte, Tokyo Night, Nord, Dracula, Gruvbox,
  Rosé Pine.
- **System tray**: open, back up now, quit; closing the window keeps Chronicle in the tray.
  Optional start with the session.
- **Shortcuts**: `Ctrl F` search, `↑` `↓` switch games, `Ctrl ,` settings, `Ctrl S` save,
  `F5` rescan.
- **Languages**: 24 languages, all fully translated (one JSON file per language in
  `src/locales/`). English and French are written by hand; the others are AI translations,
  and corrections are welcome.

## Files

Paths are given for Linux; on Windows, `~/.config` is `%APPDATA%` and `~/.cache` is
`%LOCALAPPDATA%`.

- `~/.config/ludusavi/config.yaml` (or the folder given by `LUDUSAVI_CONFIG_DIR`):
  shared with the `ludusavi` command line.
- `~/.config/ludusavi-ui/settings.json`: Chronicle's own settings (theme, tray, metadata
  providers and their keys). Kept out of `config.yaml` because Ludusavi rewrites that file
  and drops fields it does not know. Readable by you only.
- `~/.config/ludusavi-ui/schedule*.json`: automatic backup intervals and latest runs.
- `~/.cache/ludusavi-ui/`: artwork and name caches.

## Build

```bash
npm install
npx tauri build --no-bundle
./src-tauri/target/release/chronicle
```

For development: `npx tauri dev`.

Arch Linux package (installs `chronicle`, a menu entry and its icon):

```bash
cd packaging/arch && makepkg -si
```

Requirements: stable Rust, Node 20+, and on Linux WebKitGTK 4.1. On Windows the same
commands produce `src-tauri\target\release\chronicle.exe`; the
[Build workflow](.github/workflows/build.yml) builds Windows and Linux when started by hand.

## Credits and license

Chronicle is released under the MIT license (see `LICENSE`).

- Backup engine: [Ludusavi](https://github.com/mtkennerly/ludusavi) by Matthew T.
  Kennerly, MIT. The translation files in `lang/` come from Ludusavi and its translators.
  See `NOTICE`.
- Save locations: the Ludusavi manifest, built from PCGamingWiki.
- Chronicle is not affiliated with Ludusavi or PCGamingWiki.
