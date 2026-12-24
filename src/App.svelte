<script>
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { applyTheme } from "./lib/themes.js";
  import { api, buildGames, formatBytes, relative, shortPath } from "./lib/api.js";
  import { i18n, setLanguage, t } from "./lib/i18n.svelte.js";
  import logo from "./assets/logo.svg";
  import Cover from "./lib/Cover.svelte";
  import Icon from "./lib/Icon.svelte";
  import GameDetail from "./lib/GameDetail.svelte";
  import Settings from "./lib/Settings.svelte";
  import CustomGames from "./lib/CustomGames.svelte";
  import RestoreDialog from "./lib/RestoreDialog.svelte";
  import UnknownDetail from "./lib/UnknownDetail.svelte";

  let cfg = $state(null);
  let backupDirs = $state(null);
  let scanResult = $state(null);
  /** Dossiers de sauvegarde trouvés dans les préfixes Wine qu'aucun jeu connu ne revendique. */
  let unknown = $state([]);
  let discovering = $state(false);
  let meta = $state({});
  let scanning = $state(false);
  let error = $state(null);
  /** What the automatic backup could not do, until a later backup succeeds. */
  let failure = $state(null);
  let view = $state("games"); // games | settings | custom
  let settingsSection = $state("general");
  let customFocus = $state(null);
  let selected = $state(null);
  let query = $state("");
  let busy = $state(null);
  let toast = $state(null);
  let restoring = $state(null);
  let now = $state(new Date());
  let menuOpen = $state(false);
  let draft = $state(null);
  let saving = $state(false);
  let searchEl;

  const dirty = $derived(!!draft && !!cfg && stable(draft) !== stable(cfg.config));
  const games = $derived(buildGames(scanResult, backupDirs, meta, cfg?.config));
  const filtered = $derived(
    query.trim() ? games.filter((g) => g.display.toLowerCase().includes(query.trim().toLowerCase())) : games,
  );
  const groups = $derived(
    [
      { id: "changed", title: t("group.toBackUp"), tone: "changed", items: filtered.filter((g) => g.status.key === "changed" || g.status.key === "new") },
      { id: "pending", title: t("group.scanning"), items: filtered.filter((g) => g.status.key === "pending") },
      { id: "ok", title: t("group.upToDate"), items: filtered.filter((g) => g.status.key === "ok") },
      { id: "absent", title: t("group.absent"), items: filtered.filter((g) => g.status.key === "absent") },
      { id: "off", title: t("group.disabled"), items: filtered.filter((g) => g.status.key === "off") },
    ].filter((g) => g.items.length),
  );
  const flat = $derived(groups.flatMap((g) => g.items));
  const flatAll = $derived([...flat.map((g) => ({ key: g.name })), ...unknownFiltered.map((u) => ({ key: "?" + u.id }))]);
  const current = $derived(games.find((g) => g.name === selected) ?? null);
  const unknownFiltered = $derived(query.trim() ? unknown.filter((u) => u.name.toLowerCase().includes(query.trim().toLowerCase())) : unknown);
  const currentUnknown = $derived(unknown.find((u) => "?" + u.id === selected) ?? null);
  const pendingBackup = $derived(games.filter((g) => g.status.key === "changed" || g.status.key === "new"));
  const totalBytes = $derived(games.reduce((t, g) => t + g.bytes, 0));
  const nextRun = $derived(cfg?.timer?.next ? new Date(cfg.timer.next * 1000) : null);

  $effect(() => {
    if (!selected && flat.length) selected = flat[0].name;
  });

  async function loadBackups() {
    backupDirs = await api.listBackups();
    await loadMeta();
  }

  async function loadMeta() {
    const names = new Set(Object.keys(scanResult?.games ?? {}));
    for (const d of backupDirs ?? []) Object.keys(d.output?.games ?? {}).forEach((n) => names.add(n));
    const missing = [...names].filter((n) => !(n in meta));
    if (missing.length) meta = { ...meta, ...(await api.gameMeta(missing)) };
  }

  let scanId = 0;
  let lastScan = 0;

  /** The latest full scan was dropped before its end, or never ran. */
  let fullScanMissing = true;

  /** `quiet`: background scan, which leaves the buttons usable. Only the latest scan counts. */
  async function runScan({ quiet = false } = {}) {
    const id = ++scanId;
    fullScanMissing = true;
    if (!quiet) scanning = true;
    try {
      const result = await api.scan();
      if (id !== scanId) return;
      fullScanMissing = false;
      scanResult = result;
      await loadMeta();
      discover();
    } catch (e) {
      if (!quiet) error = String(e);
    } finally {
      if (!quiet) scanning = false;
      lastScan = Date.now();
    }
  }

  /** Scans only these games. A full scan tries the whole database (over 50,000 games), whatever
   *  the number of installed games: it is only needed to find new ones. */
  async function rescan(names, { quiet = false } = {}) {
    if (!scanResult) return runScan();
    const id = ++scanId;
    if (!quiet) scanning = true;
    try {
      const result = await api.scan(names);
      if (id !== scanId) return;
      const others = Object.entries(scanResult.games ?? {}).filter(([name]) => !names.includes(name));
      scanResult = { ...scanResult, games: { ...Object.fromEntries(others), ...result.games } };
      await loadMeta();
    } catch (e) {
      if (!quiet) error = String(e);
    } finally {
      if (!quiet) scanning = false;
      lastScan = Date.now();
    }
    // This took the place of a full scan that was still running: start it again.
    if (fullScanMissing && id === scanId) runScan({ quiet: true });
  }

  /** The automatic backup runs outside the app: read its state and the backup list again. */
  async function refreshTimer() {
    const { timer } = await api.config();
    const ran = cfg.timer?.next !== timer?.next;
    cfg = { ...cfg, timer };
    if (ran && !busy) await loadBackups();
  }

  /** Back on the window, maybe after a game: what is on screen may be out of date. */
  async function onFocus() {
    if (!cfg || !scanResult || busy || scanning || restoring || Date.now() - lastScan < 10000) return;
    lastScan = Date.now();
    try {
      await refreshTimer();
    } catch (e) {
      console.warn("focus", e);
    }
    if (!busy && !scanning) await rescan(games.map((g) => g.name), { quiet: true });
  }

  // Games whose save files changed on disk, reported by the folder watcher.
  const touched = new Set();
  let touchedTimer = null;

  function checkTouched() {
    clearTimeout(touchedTimer);
    if (!touched.size) return;
    if (busy || scanning || restoring || !scanResult || fullScanMissing) {
      touchedTimer = setTimeout(checkTouched, 2000);
      return;
    }
    const names = [...touched];
    touched.clear();
    rescan(names, { quiet: true });
  }

  /** The watcher backed up a game by itself. */
  async function onBackedUp(name) {
    now = new Date();
    if (!busy) await loadBackups().catch((e) => console.warn("backups", e));
    touched.add(name);
    checkTouched();
  }

  async function loadFailure() {
    failure = await api.backupFailure().catch(() => null);
  }

  async function dismissFailure() {
    await api.dismissBackupFailure();
    failure = null;
  }

  function tick() {
    now = new Date();
    loadFailure();
    if (cfg?.timer?.enabled && (!nextRun || nextRun < now)) refreshTimer().catch(() => {});
  }

  async function discover() {
    discovering = true;
    try {
      const claimed = Object.values(scanResult?.games ?? {}).flatMap((g) => Object.keys(g.files ?? {}));
      const ui = await api.uiSettings();
      unknown = await api.discoverUnknown(claimed, ui.ignoredDiscoveries ?? []);
    } catch (e) {
      console.warn("discover", e);
    } finally {
      discovering = false;
    }
  }

  /** Crée le jeu personnalisé correspondant et l'enregistre tout de suite dans config.yaml. */
  async function addUnknown(item, name, paths) {
    busy = { label: t("busy.adding", { name }) };
    try {
      const entry = { name, integration: "extend", files: paths, registry: [], installDir: [], winePrefix: [] };
      const base = structuredClone($state.snapshot(cfg.config));
      base.customGames = [...base.customGames.filter((g) => g.name !== name), entry];
      const saved = await api.saveConfig(normalize(base));
      cfg = { ...cfg, config: saved };
      if (item.steamId) {
        const ui = await api.uiSettings();
        ui.steamIds = { ...(ui.steamIds ?? {}), [name]: item.steamId };
        await api.saveUiSettings(ui);
        delete meta[name];
      }
      if (draft) draft.customGames = [...draft.customGames.filter((g) => g.name !== name), structuredClone(entry)];
      unknown = unknown.filter((u) => u.id !== item.id);
      notify(t("toast.added", { name }));
      selected = name;
      await rescan([name]);
    } catch (e) {
      notify(String(e), "warn");
    } finally {
      busy = null;
    }
  }

  async function ignoreUnknown(item) {
    const ui = await api.uiSettings();
    ui.ignoredDiscoveries = [...new Set([...(ui.ignoredDiscoveries ?? []), ...item.paths.map((p) => p.path)])];
    await api.saveUiSettings(ui);
    const i = flatAll.findIndex((x) => x.key === "?" + item.id);
    unknown = unknown.filter((u) => u.id !== item.id);
    selected = flatAll[i + 1]?.key ?? flatAll[i - 1]?.key ?? null;
    notify(t("toast.ignored", { name: item.name }));
  }

  async function loadConfig() {
    cfg = await api.config();
    await setLanguage(cfg.config.language);
  }

  async function refresh() {
    error = null;
    try {
      await loadConfig();
      await loadBackups();
    } catch (e) {
      error = String(e);
    }
    runScan();
  }

  function notify(text, tone = "ok") {
    toast = { text, tone };
    setTimeout(() => (toast = null), 4200);
  }

  async function backUp(names) {
    scanId++; // a scan still running would show the state from before this backup
    busy = { label: names.length === 1 ? t("busy.backingUpOne", { name: names[0] }) : t("busy.backingUpMany", { n: names.length }) };
    try {
      const out = await api.backUp(names);
      const failed = out?.errors?.someGamesFailed;
      // The engine writes nothing when the saves are identical to the latest backup.
      const results = Object.values(out?.games ?? {});
      const unchanged = !failed && results.length > 0 && results.every((g) => g.change === "Same");
      if (unchanged) notify(t("detail.nothingChanged"));
      else notify(failed ? t("toast.backupErrors") : names.length === 1 ? t("toast.backedUpOne", { name: names[0] }) : t("toast.backedUpMany", { n: names.length }), failed ? "warn" : "ok");
      cfg = await api.config();
      await loadBackups();
      now = new Date();
      busy = null; // the backup is done: do not show it as running during the rescan
      await loadFailure();
      await rescan(names);
    } catch (e) {
      notify(String(e), "warn");
    } finally {
      busy = null;
    }
  }

  async function restored({ name, display }) {
    restoring = null;
    notify(t("toast.restored", { name: display }));
    await rescan([name]);
  }

  function open(target, section) {
    menuOpen = false;
    if ((target === "settings" || target === "custom") && !draft && cfg) draft = structuredClone($state.snapshot(cfg.config));
    if (section) settingsSection = section;
    if (document.activeElement === searchEl) searchEl.blur();
    view = target;
  }

  function customize(gameName) {
    open("custom");
    customFocus = gameName;
  }

  async function save() {
    saving = true;
    try {
      const saved = await api.saveConfig(normalize($state.snapshot(draft)));
      cfg = { ...cfg, config: saved, backupPath: saved.backup.path, restorePath: saved.restore.path };
      draft = structuredClone(saved);
      await setLanguage(saved.language);
      notify(t("toast.saved"));
      await loadBackups();
      runScan();
    } catch (e) {
      notify(String(e), "warn");
    } finally {
      saving = false;
    }
  }

  /** JSON indépendant de l'ordre des clés, pour comparer brouillon et config enregistrée. */
  function stable(v) {
    return JSON.stringify(v, (_, x) => (x && typeof x === "object" && !Array.isArray(x) ? Object.fromEntries(Object.entries(x).sort(([a], [b]) => (a < b ? -1 : 1))) : x));
  }

  /** Retire les lignes vides laissées dans les formulaires avant d'écrire config.yaml. */
  function normalize(c) {
    const filled = (xs) => (xs ?? []).map((x) => (typeof x === "string" ? x.trim() : x)).filter(Boolean);
    c.roots = c.roots.filter((r) => r.path?.trim()).map((r) => (r.store === "lutris" ? { ...r, database: r.database?.trim() || null } : r));
    c.backup.filter.ignoredPaths = filled(c.backup.filter.ignoredPaths);
    c.redirects = c.redirects.filter((r) => r.source?.trim() && r.target?.trim());
    c.manifest.secondary = (c.manifest.secondary ?? []).filter((m) => (m.url ?? m.path ?? "").trim());
    c.runtime.threads = c.runtime.threads == null ? null : Math.max(1, Math.round(Number(c.runtime.threads)) || 1);
    for (const g of c.customGames) {
      for (const k of ["files", "registry", "installDir", "winePrefix", "executables"]) if (g[k]) g[k] = filled(g[k]);
      if (g.alias === "") delete g.alias;
    }
    c.customGames = c.customGames.filter((g) => g.name?.trim());
    return c;
  }

  function discard() {
    draft = structuredClone($state.snapshot(cfg.config));
  }

  function onKey(e) {
    const mod = e.ctrlKey || e.metaKey;
    if (e.key === "Escape" && menuOpen) {
      menuOpen = false;
      return;
    }
    if (mod && e.key.toLowerCase() === "f") {
      e.preventDefault();
      view = "games";
      setTimeout(() => searchEl?.focus());
      return;
    }
    if (mod && e.key === ",") {
      e.preventDefault();
      open("settings");
      return;
    }
    if (mod && e.key.toLowerCase() === "s" && dirty) {
      e.preventDefault();
      save();
      return;
    }
    if (e.key === "F5" || (mod && e.key.toLowerCase() === "r")) {
      e.preventDefault();
      refresh();
      return;
    }
    const typing = ["INPUT", "SELECT", "TEXTAREA"].includes(e.target.tagName);
    if (view !== "games" || restoring || (typing && e.target !== searchEl)) return;
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const i = flatAll.findIndex((g) => g.key === selected);
      const next = flatAll[Math.max(0, Math.min(flatAll.length - 1, i + (e.key === "ArrowDown" ? 1 : -1)))];
      if (next) {
        selected = next.key;
        document.getElementById(`game-${CSS.escape(next.key)}`)?.scrollIntoView({ block: "nearest" });
      }
    }
  }

  /** « Sauvegarder maintenant » depuis l'icône de notification : comme le timer, tous les jeux modifiés. */
  async function trayBackup() {
    if (busy) return;
    // Known games first, which is quick; look for new ones only if none of them changed.
    await rescan(games.map((g) => g.name));
    if (!pendingBackup.length) await runScan();
    const names = pendingBackup.map((g) => g.name);
    if (names.length) await backUp(names);
    else notify(t("footer.allUpToDate"));
  }

  onMount(() => {
    refresh();
    loadFailure();
    api.uiSettings().then((u) => u?.theme && applyTheme(u.theme)).catch(() => {});
    const unlisten = listen("tray-backup", trayBackup);
    const unwatch = [
      listen("saves-changed", ({ payload }) => { payload.forEach((x) => touched.add(x)); checkTouched(); }),
      listen("game-backed-up", ({ payload }) => { onBackedUp(payload); loadFailure(); }),
      listen("backup-failed", loadFailure),
    ];
    const timer = setInterval(tick, 30000);
    return () => {
      clearInterval(timer);
      clearTimeout(touchedTimer);
      [unlisten, ...unwatch].forEach((x) => x.then((f) => f()));
    };
  });
</script>

<svelte:window onkeydown={onKey} onfocus={onFocus} onclick={() => (menuOpen = false)} />

<div class="shell" lang={i18n.lang}>
  <aside aria-label={t("aside.label")}>
    <div class="top">
      <div class="brand-row">
        <button class="brand" onclick={() => (view = "games")}><img src={logo} alt="" width="60" height="60" /><span class="brand-name">Chronicle<small>{t("brand.tagline")}</small></span></button>
        <div class="menu-wrap">
          <button
            class="gear"
            class:active={view !== "games"}
            aria-label={t("menu.open")}
            aria-haspopup="menu"
            aria-expanded={menuOpen}
            title={t("menu.open")}
            onclick={(e) => { e.stopPropagation(); menuOpen = !menuOpen; }}
          >
            <Icon name="gear" size={18} />
            {#if dirty}<span class="badge" aria-hidden="true"></span>{/if}
          </button>
          {#if menuOpen}
            <div class="menu" role="menu" tabindex="-1" onclick={(e) => e.stopPropagation()} onkeydown={() => {}}>
              <button role="menuitem" onclick={() => open("settings")}><Icon name="gear" size={15} />{t("menu.settings")}<kbd>Ctrl ,</kbd></button>
              <button role="menuitem" onclick={() => open("custom")}><Icon name="games" size={15} />{t("menu.customGames")}</button>
              <button role="menuitem" onclick={() => open("settings", "cloud")}><Icon name="cloud" size={15} />{t("menu.cloud")}</button>
              <div class="sep"></div>
              <button role="menuitem" onclick={() => { menuOpen = false; refresh(); }}><Icon name="refresh" size={15} />{t("menu.rescan")}<kbd>F5</kbd></button>
              <button role="menuitem" onclick={() => { menuOpen = false; api.openPath(cfg?.configPath); }}><Icon name="folder" size={15} />{t("menu.openConfig")}</button>
            </div>
          {/if}
        </div>
      </div>
      <label class="search">
        <Icon name="search" size={15} />
        <input bind:this={searchEl} bind:value={query} placeholder={t("search.placeholder", { n: games.length })} aria-label={t("search.label")} onclick={() => (view = "games")} oninput={() => (view = "games")} />
        <kbd>Ctrl F</kbd>
      </label>
    </div>

    <div class="list">
      {#if !backupDirs && !error}
        {#each Array(7) as _}
          <div class="row"><div class="skeleton" style="width:32px;height:48px"></div><div style="flex:1;display:flex;flex-direction:column;gap:6px"><div class="skeleton" style="height:12px;width:70%"></div><div class="skeleton" style="height:10px;width:40%"></div></div></div>
        {/each}
      {/if}
      {#each groups as group (group.id)}
        <div class="eyebrow group" class:tone-changed={group.tone === "changed"}>{group.title}<span>{group.items.length}</span></div>
        {#each group.items as g (g.name)}
          <button
            id="game-{g.name}"
            class="row"
            class:selected={view === "games" && selected === g.name}
            class:dim={g.status.key === "absent" || g.status.key === "off"}
            onclick={() => { selected = g.name; view = "games"; }}
          >
            <Cover steamId={g.steamId} name={g.display} class="thumb" />
            <span class="row-text">
              <span class="row-title">{g.display}</span>
              <span class="row-sub">
                {#if g.status.key === "changed" || g.status.key === "new"}
                  {t("row.files", { n: g.changes.length })} · {g.lastBackup ? relative(g.lastBackup, now) : t("row.never")}
                {:else if g.lastBackup}
                  {relative(g.lastBackup, now)}
                {:else}
                  {t("row.neverBackedUp")}
                {/if}
              </span>
            </span>
            {#if g.status.key === "changed" || g.status.key === "new"}
              <span class="count" title={t(`status.${g.status.key}`)}>{g.changes.length > 99 ? "99+" : g.changes.length || "!"}</span>
            {/if}
          </button>
        {/each}
      {/each}
      {#if unknownFiltered.length}
        <div class="eyebrow group tone-unknown" title={t("group.unknownHelp")}>{t("group.unknown")}<span>{unknownFiltered.length}</span></div>
        {#each unknownFiltered as u (u.id)}
          <button id="game-?{u.id}" class="row" class:selected={view === "games" && selected === "?" + u.id} onclick={() => { selected = "?" + u.id; view = "games"; }}>
            <Cover steamId={u.steamId} name={u.name} class="thumb" />
            <span class="row-text">
              <span class="row-title">{u.name}</span>
              <span class="row-sub">{[formatBytes(u.bytes), u.modified ? relative(new Date(u.modified), now) : null].filter(Boolean).join(" · ")}</span>
            </span>
          </button>
        {/each}
      {:else if discovering && !scanning}
        <div class="scan-note"><span class="spin"><Icon name="loader" size={14} /></span>{t("scan.discovering")}</div>
      {/if}
      {#if scanning}
        <div class="scan-note"><span class="spin"><Icon name="loader" size={14} /></span>{t("scan.running")}</div>
      {/if}
    </div>

    <footer>
      <div class="status-line">
        <span class="dot" class:ok={cfg?.timer?.enabled}></span>
        <span>
          <button class="timer-link" title={t("settings.schedule")} onclick={() => open("settings", "schedule")}>
            {cfg?.timer?.enabled && nextRun ? t("footer.next", { when: relative(nextRun, now) }) : cfg?.timer?.enabled ? t("settings.schedule") : t("footer.inactive")}
          </button>
          <small title={cfg?.backupPath}>{shortPath(cfg?.backupPath ?? "")} · {formatBytes(totalBytes)}</small>
        </span>
      </div>
      <button class="btn {pendingBackup.length ? 'btn-primary' : 'btn-glass'}" style="width:100%;justify-content:center" disabled={!!busy || scanning} onclick={() => (pendingBackup.length ? backUp(pendingBackup.map((g) => g.name)) : trayBackup())}>
        <Icon name="save" size={16} stroke={2.4} />
        {pendingBackup.length ? t("footer.backUpN", { n: pendingBackup.length }) : t("action.backUpNow")}
      </button>
    </footer>
  </aside>

  <main>
    {#if error}
      <div class="error-banner"><Icon name="warn" /> {error} <button class="btn btn-ghost btn-small" onclick={refresh}>{t("action.retry")}</button></div>
    {/if}
    {#if failure}
      <div class="error-banner" role="alert">
        <Icon name="warn" />
        {failure.message ? t("failure.general", { error: failure.message }) : t("failure.games", { names: failure.games.join(", ") })}
        <button class="btn btn-ghost btn-small" onclick={dismissFailure}>{t("action.close")}</button>
      </div>
    {/if}
    {#if view === "settings" && draft}
      <Settings bind:config={draft} {cfg} {games} bind:section={settingsSection} onCloudChanged={loadConfig} onSchedule={(timer) => (cfg = { ...cfg, timer })} onOpenCustom={(name) => (typeof name === "string" ? customize(name) : open("custom"))} {notify} />
    {:else if view === "custom" && draft}
      <CustomGames bind:config={draft} {games} bind:focus={customFocus} />
    {:else if currentUnknown}
      {#key currentUnknown.id}
        <UnknownDetail item={currentUnknown} {now} busy={!!busy} onAdd={(name, paths) => addUnknown(currentUnknown, name, paths)} onIgnore={() => ignoreUnknown(currentUnknown)} />
      {/key}
    {:else if current}
      {#key current.name}
        <GameDetail
          game={current}
          {cfg}
          {now}
          {scanning}
          {notify}
          onSchedule={(timer) => (cfg = { ...cfg, timer })}
          onOpenSchedule={() => open("settings", "schedule")}
          busy={!!busy}
          onBackUp={() => backUp([current.name])}
          onRestore={(entry) => (restoring = { game: current, entry })}
          onCustomize={() => customize(current.name)}
        />
      {/key}
    {:else if backupDirs}
      <div class="empty">{t("empty.noGames")}</div>
    {/if}

    {#if dirty && view !== "games"}
      <div class="savebar" role="region" aria-label={t("save.region")}>
        <span>{t("save.unsaved")}</span>
        <button class="btn btn-ghost btn-small" onclick={discard} disabled={saving}>{t("action.discard")}</button>
        <button class="btn btn-primary btn-small" onclick={save} disabled={saving}>
          {#if saving}<span class="spin" style="display:inline-flex"><Icon name="loader" size={14} /></span>{/if}{t("action.save")}<kbd class="on-accent">Ctrl S</kbd>
        </button>
      </div>
    {/if}
  </main>
</div>

{#if restoring}
  <RestoreDialog game={restoring.game} entry={restoring.entry} onClose={() => (restoring = null)} onDone={() => restored(restoring.game)} />
{/if}

{#if busy}
  <div class="busy" role="status"><span class="spin"><Icon name="loader" /></span>{busy.label}</div>
{/if}
{#if toast}
  <div class="toast" class:warn={toast.tone === "warn"} role="status"><Icon name={toast.tone === "warn" ? "warn" : "check"} />{toast.text}</div>
{/if}

<style>
  .shell { display: flex; height: 100%; }
  aside { width: 330px; flex: none; border-right: 1px solid var(--line); display: flex; flex-direction: column; min-height: 0; }
  .top { padding: 18px 18px 12px; display: flex; flex-direction: column; gap: 14px; }
  .brand-row { display: flex; align-items: center; justify-content: space-between; }
  .brand { display: inline-flex; align-items: center; gap: 10px; margin: -6px 0 -6px -8px; text-align: left; font-family: var(--display); font-weight: 600; font-size: 21px; letter-spacing: -0.01em; padding: 0; }
  .brand img { filter: drop-shadow(0 4px 12px rgba(125, 211, 192, 0.18)); }
  .brand-name { display: flex; flex-direction: column; line-height: 1.1; }
  .brand-name small { font-family: "Inter Variable", sans-serif; font-weight: 500; font-size: 11px; letter-spacing: .02em; color: var(--muted); margin-top: 3px; }
  .menu-wrap { position: relative; }
  .gear { position: relative; width: 38px; height: 38px; border-radius: 10px; display: inline-flex; align-items: center; justify-content: center; color: var(--muted); transition: background .12s, color .12s; }
  .gear:hover, .gear[aria-expanded="true"] { background: var(--hover); color: var(--text); }
  .gear.active { color: var(--accent); }
  .badge { position: absolute; top: 7px; right: 7px; width: 8px; height: 8px; border-radius: 50%; background: var(--changed); box-shadow: 0 0 0 2px var(--bg); }
  .menu {
    position: absolute; top: 44px; right: 0; z-index: 40; width: 250px; padding: 6px;
    background: var(--overlay); border: 1px solid var(--line-strong); border-radius: 14px;
    box-shadow: 0 18px 50px var(--shadow); display: flex; flex-direction: column; gap: 2px;
  }
  .menu button { display: flex; align-items: center; gap: 10px; height: 38px; padding: 0 10px; border-radius: 9px; text-align: left; font-size: 13.5px; }
  .menu button:hover, .menu button:focus-visible { background: var(--hover); }
  .menu button :global(svg) { color: var(--muted); }
  .menu kbd { margin-left: auto; }
  .menu .sep { height: 1px; background: var(--line); margin: 4px 6px; }
  .search { display: flex; align-items: center; gap: 8px; height: 40px; padding: 0 12px; border-radius: 10px; background: var(--raised); color: var(--faint); border: 1px solid transparent; }
  .search:focus-within { border-color: var(--line-strong); }
  .search input { flex: 1; min-width: 0; background: none; border: 0; outline: none; color: var(--text); font: inherit; }
  .search input::placeholder { color: var(--faint); }

  .list { flex: 1; overflow-y: auto; padding: 0 10px 12px; display: flex; flex-direction: column; gap: 2px; }
  .group { padding: 14px 10px 6px; display: flex; justify-content: space-between; color: var(--faint); }
  .group span { font-weight: 600; }
  .group.tone-changed { color: var(--changed); }
  .row { display: flex; align-items: center; gap: 12px; padding: 7px 10px; border-radius: 10px; text-align: left; width: 100%; transition: background 0.12s; }
  .row:hover { background: var(--hover); }
  .row.selected { background: var(--active); }
  .row.dim :global(.thumb) { opacity: 0.55; filter: saturate(0.6); }
  .row.dim .row-title { color: var(--muted); }
  .row :global(.thumb) { width: 32px; height: 48px; border-radius: 5px; flex: none; font-size: 11px; }
  .row-text { display: flex; flex-direction: column; gap: 2px; min-width: 0; flex: 1; }
  .row-title { font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .row-sub { font-size: 12px; color: var(--muted); }
  .dot { width: 8px; height: 8px; border-radius: 50%; flex: none; background: var(--faint); }
  .count { flex: none; min-width: 20px; height: 20px; padding: 0 6px; border-radius: 10px; display: flex; align-items: center; justify-content: center; font-size: 11px; font-weight: 700; line-height: 1; background: var(--new); color: var(--new-ink); }
  .group.tone-unknown { color: var(--changed); }
  .dot.ok { background: var(--accent); box-shadow: 0 0 0 3px var(--accent-soft); }
  .scan-note { display: flex; align-items: center; gap: 8px; padding: 14px 10px; color: var(--muted); font-size: 12px; }
  .scan-note .spin, .busy .spin { display: inline-flex; }

  footer { padding: 14px 18px 18px; border-top: 1px solid var(--line); display: flex; flex-direction: column; gap: 12px; }
  .status-line { display: flex; gap: 10px; align-items: flex-start; font-size: 13px; font-weight: 600; }
  .status-line .dot { margin-top: 5px; }
  .status-line > span { min-width: 0; }
  .timer-link { padding: 0; text-align: left; font: inherit; color: inherit; }
  .timer-link:hover { color: var(--accent); text-decoration: underline; }
  .status-line small { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; display: block; font-weight: 400; color: var(--muted); font-size: 12px; margin-top: 3px; }

  main { flex: 1; min-width: 0; overflow-y: auto; position: relative; }
  .empty { padding: 60px; color: var(--muted); }
  .error-banner { margin: 16px 24px 0; padding: 12px 16px; border-radius: 12px; background: var(--danger-soft); color: var(--danger); display: flex; gap: 10px; align-items: center; }
  .error-banner button { margin-left: auto; }
  .savebar {
    position: sticky; bottom: 18px; margin: 0 auto 18px; width: fit-content; z-index: 30;
    display: flex; align-items: center; gap: 10px; padding: 8px 8px 8px 18px; border-radius: 14px;
    background: var(--overlay); border: 1px solid var(--line-strong); box-shadow: 0 12px 40px var(--shadow); font-weight: 600;
  }
  .savebar span { margin-right: 8px; color: var(--changed); }
  kbd.on-accent { color: var(--accent-ink); border-color: color-mix(in srgb, var(--accent-ink) 35%, transparent); }

  .busy, .toast {
    position: fixed; bottom: 22px; left: 50%; transform: translateX(-50%);
    display: flex; align-items: center; gap: 10px; padding: 12px 18px; border-radius: 14px;
    background: var(--overlay); border: 1px solid var(--line-strong); box-shadow: 0 12px 40px var(--shadow);
    font-weight: 600; z-index: 50; max-width: 80vw;
  }
  .toast { color: var(--accent); }
  .toast.warn { color: var(--changed); }
</style>
