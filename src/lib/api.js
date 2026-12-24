import { invoke } from "@tauri-apps/api/core";
import { i18n } from "./i18n.svelte.js";

export const api = {
  config: () => invoke("get_config"),
  listBackups: () => invoke("list_backups"),
  backupFailure: () => invoke("backup_failure"),
  dismissBackupFailure: () => invoke("dismiss_backup_failure"),
  scan: (games = null) => invoke("scan", { games }),
  backUp: (games) => invoke("back_up", { games }),
  restore: (game, dir, backup, preview) => invoke("restore", { game, dir, backup, preview }),
  gameMeta: (games) => invoke("game_meta", { games }),
  artwork: (steamId, name, kind) => invoke("artwork", { steamId, name, kind }),
  clearArtwork: () => invoke("clear_artwork_cache"),
  checkIgdb: (clientId, clientSecret) => invoke("check_igdb", { clientId, clientSecret }),
  discoverUnknown: (claimed, ignored) => invoke("discover_unknown", { claimed, ignored }),
  autostart: () => invoke("autostart_enabled"),
  setAutostart: (enabled) => invoke("set_autostart", { enabled }),
  setSchedule: (enabled, minutes) => invoke("set_schedule", { enabled, minutes }),
  setGameSchedule: (game, minutes) => invoke("set_game_schedule", { game, minutes }),
  openPath: (path) => invoke("open_path", { path }),
  saveConfig: (config) => invoke("save_config", { config }),
  languages: () => invoke("languages"),
  translations: (language) => invoke("translations", { language }),
  uiSettings: () => invoke("ui_settings"),
  saveUiSettings: (settings) => invoke("save_ui_settings", { settings }),
  detectRoots: () => invoke("detect_roots"),
  cloudStatus: () => invoke("cloud_status"),
  cloudConfigure: (remote, password) => invoke("cloud_configure", { remote, password }),
  cloudRemove: () => invoke("cloud_remove"),
  cloudSync: (direction, preview) => invoke("cloud_sync", { direction, preview }),
};

const STATUS = {
  New: { key: "new", label: "Nouveau" },
  Different: { key: "changed", label: "Modifié" },
  Same: { key: "ok", label: "À jour" },
};

/** Assemble la vue « jeu » à partir de l'aperçu de sauvegarde et des listes de sauvegardes. */
export function buildGames(scan, backupDirs, meta, config) {
  const names = new Set();
  const scanGames = scan?.games ?? {};
  Object.keys(scanGames).forEach((n) => names.add(n));
  for (const d of backupDirs ?? []) Object.keys(d.output?.games ?? {}).forEach((n) => names.add(n));

  const ignored = new Set(config?.backup?.ignoredGames ?? []);
  const games = [];
  for (const name of names) {
    const s = scanGames[name];
    const history = [];
    for (const d of backupDirs ?? []) {
      const g = d.output?.games?.[name];
      if (!g?.backups) continue;
      for (const b of g.backups) {
        history.push({ ...b, dir: d.dir, role: d.role, backupPath: g.backupPath, date: new Date(b.when) });
      }
    }
    history.sort((a, b) => b.date - a.date);

    const files = Object.entries(s?.files ?? {}).map(([path, f]) => ({ path, ...f }));
    const live = files.filter((f) => !f.ignored);
    const changes = live.filter((f) => f.change === "New" || f.change === "Different" || f.change === "Removed");
    const bytes = live.reduce((t, f) => t + (f.bytes || 0), 0);
    const changedBytes = changes.reduce((t, f) => t + (f.bytes || 0), 0);

    let status;
    if (ignored.has(name) || s?.decision === "Ignored") status = { key: "off", label: "Désactivé" };
    else if (!s) status = scan ? { key: "absent", label: "Introuvable" } : { key: "pending", label: "Analyse…" };
    else status = STATUS[s.change] ?? { key: "ok", label: "À jour" };

    games.push({
      name,
      display: meta?.[name]?.display ?? name,
      steamId: meta?.[name]?.steamId ?? null,
      custom: meta?.[name]?.custom ?? false,
      status,
      history,
      files,
      changes,
      bytes,
      changedBytes,
      ...locate(live.map((f) => f.path)),
      lastBackup: history[0]?.date ?? null,
    });
  }
  const order = { changed: 0, new: 1, pending: 2, ok: 3, absent: 4, off: 5 };
  games.sort((a, b) => order[a.status.key] - order[b.status.key] || a.display.localeCompare(b.display, "fr"));
  return games;
}

/** Regroupe les fichiers par emplacement (ex. compatdata d'un côté, userdata Steam de l'autre). */
function locate(paths) {
  const groups = [];
  for (const p of paths) {
    const parent = p.slice(0, p.lastIndexOf("/")) || "/";
    const g = groups.find((g) => {
      const c = commonDir([g.dir + "/x", parent + "/x"]);
      return c.split("/").length >= 8;
    });
    if (g) {
      g.dir = commonDir([g.dir + "/x", parent + "/x"]);
      g.count++;
    } else groups.push({ dir: parent, count: 1 });
  }
  groups.sort((a, b) => b.count - a.count);
  return { locations: groups.map((g) => g.dir), saveRoot: groups[0]?.dir ?? null };
}

function commonDir(paths) {
  if (!paths.length) return null;
  const split = paths.map((p) => p.split("/"));
  const first = split[0];
  let i = 0;
  while (i < first.length - 1 && split.every((s) => s[i] === first[i])) i++;
  return first.slice(0, i).join("/") || "/";
}

const loc = () => i18n.lang || "fr-FR";
const units = { "fr-FR": ["o", "Ko", "Mo", "Go"] };

export function formatBytes(n) {
  if (n == null) return "";
  const u = units[loc()] ?? ["B", "KB", "MB", "GB"];
  let i = 0;
  let v = n;
  while (v >= 1024 && i < u.length - 1) { v /= 1024; i++; }
  return `${v.toLocaleString(loc(), { maximumFractionDigits: v < 10 && i > 0 ? 1 : 0 })} ${u[i]}`;
}

export function relative(date, now = new Date()) {
  if (!date) return "—";
  const rtf = new Intl.RelativeTimeFormat(loc(), { numeric: "auto" });
  const s = (date - now) / 1000;
  const abs = Math.abs(s);
  if (abs < 60) return rtf.format(0, "second");
  if (abs < 3600) return rtf.format(Math.round(s / 60), "minute");
  if (abs < 86400) return rtf.format(Math.round(s / 3600), "hour");
  if (abs < 86400 * 7) return rtf.format(Math.round(s / 86400), "day");
  return new Intl.DateTimeFormat(loc(), { day: "numeric", month: "short", year: date.getFullYear() !== now.getFullYear() ? "numeric" : undefined }).format(date);
}

export const fullDate = (d) =>
  new Intl.DateTimeFormat(loc(), { day: "numeric", month: "long", year: "numeric", hour: "2-digit", minute: "2-digit" }).format(d);

export function shortPath(p) {
  // /home/<nom>/… (Linux), /Users/<nom>/… (macOS), C:/Users/<nom>/… (Windows) → ~/…
  const m = p?.match(/^(?:\/home|\/Users|[A-Za-z]:[\\/]Users)[\\/][^\\/]+/);
  return m ? "~" + p.slice(m[0].length) : p;
}
