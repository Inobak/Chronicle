// Localisation de l'interface : un fichier par langue dans src/locales (clé → texte).
// L'anglais (en-US) est la référence ; une clé absente d'une langue reprend la traduction
// équivalente de Ludusavi (lang/*.ftl) si elle existe, sinon l'anglais.
//
// Pluriels : « {n} file|{n} files » (singulier|pluriel), ou par catégorie CLDR
// « one:{n} файл|few:{n} файла|many:{n} файлов|other:{n} файла ».

import { api } from "./api.js";

export const i18n = $state({ lang: "fr-FR", ftl: {} });

// Libellés équivalents dans les traductions de Ludusavi (lang/*.ftl).
const FTL = {
  "action.restore": "button-restore", "action.cancel": "button-cancel", "action.backUpNow": "button-backup",
  "settings.cloud": "label-cloud", "settings.retention": "label-retention", "settings.manifest": "label-manifest",
  "settings.sources": "field-roots", "settings.filters": "label-filter",
  "cloud.remote": "label-remote", "cloud.host": "label-host", "cloud.port": "label-port", "cloud.username": "label-username",
  "cloud.password": "label-password", "cloud.provider": "label-provider", "cloud.folder": "label-folder",
  "cloud.upload": "button-upload", "cloud.download": "button-download", "cloud.remoteName": "label-remote-name",
  "cloud.args": "label-arguments", "cloud.kind.None": "label-none", "cloud.kind.Custom": "label-custom",
  "custom.alias": "label-alias", "custom.integration": "label-integration", "custom.extend": "button-extend-manifest",
  "custom.override": "button-override-manifest", "custom.registry": "field-custom-registry", "custom.paths": "field-custom-files",
  "custom.add": "button-add-game", "custom.kindGame": "label-game", "custom.installDir": "label-installed-name",
  "retention.full": "field-retention-full", "retention.differential": "field-retention-differential",
  "storage.format": "field-backup-format", "storage.compression": "field-backup-compression", "storage.level": "field-backup-compression-level",
  "storage.backupDir": "field-backup-target", "storage.restoreDir": "field-restore-source", "storage.compNone": "label-none",
  "sources.redirects": "field-redirects", "label.enabled": "label-enabled", "custom.enabled": "label-enabled",
  "status.off": "label-disabled", "status.new": "label-new", "advanced.threads": "label-threads", "manifest.file": "label-file",
  "store.steam": "store-steam", "store.otherWine": "store-other-wine", "store.heroic": "store-heroic", "store.lutris": "store-lutris",
  "store.epic": "store-epic", "store.gog": "store-gog", "store.gogGalaxy": "store-gog-galaxy", "store.legendary": "store-legendary",
  "store.faugus": "store-faugus", "store.ea": "store-ea", "store.origin": "store-origin", "store.uplay": "store-uplay",
  "store.microsoft": "store-microsoft", "store.prime": "store-prime", "store.otherHome": "store-other-home",
  "store.otherLinux": "store-other-linux", "store.otherWindows": "store-other-windows", "store.otherMac": "store-other-mac", "store.other": "store-other",
};

const LOCALES = Object.fromEntries(
  Object.entries(import.meta.glob("../locales/*.json", { eager: true, import: "default" })).map(([path, dict]) => [
    path.split("/").pop().replace(".json", ""),
    dict,
  ]),
);
const en = LOCALES["en-US"];

function pick(lang) {
  return LOCALES[lang] ?? null;
}

/** Part des libellés traduits dans une langue (0–100). */
export function coverage(lang) {
  const own = pick(lang);
  if (!own) return 0;
  const keys = Object.keys(en);
  return Math.floor((100 * keys.filter((k) => own[k] != null).length) / keys.length);
}

function plural(s, n, lang) {
  const parts = s.split("|");
  if (parts.every((p) => /^(zero|one|two|few|many|other):/.test(p))) {
    const forms = Object.fromEntries(parts.map((p) => [p.slice(0, p.indexOf(":")), p.slice(p.indexOf(":") + 1)]));
    let cat = "other";
    try { cat = new Intl.PluralRules(lang).select(n); } catch {}
    return forms[cat] ?? forms.other ?? parts[0];
  }
  let cat = "other";
  try { cat = new Intl.PluralRules(lang).select(n); } catch {}
  return cat === "one" ? parts[0] : parts[parts.length - 1];
}

export function t(key, vars = {}) {
  const own = pick(i18n.lang);
  let s = own?.[key];
  if (s == null && FTL[key] && i18n.ftl[FTL[key]]) s = i18n.ftl[FTL[key]].replace(/\s*:\s*$/, "");
  s ??= en[key] ?? key;
  if (s.includes("|") && vars.n != null) s = plural(s, vars.n, i18n.lang || "en");
  return s.replace(/\{(\w+)\}/g, (_, k) => (vars[k] ?? `{${k}}`));
}

export async function setLanguage(lang) {
  if (!lang) return;
  i18n.ftl = await api.translations(lang).catch(() => ({}));
  i18n.lang = lang;
  document.documentElement.lang = lang;
}
