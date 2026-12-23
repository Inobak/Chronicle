<script>
  import { onMount } from "svelte";
  import { api, relative, shortPath } from "./api.js";
  import { t, coverage } from "./i18n.svelte.js";
  import { THEMES, applyTheme } from "./themes.js";
  import Icon from "./Icon.svelte";
  import Toggle from "./Toggle.svelte";
  import PathField from "./PathField.svelte";
  import IntervalPicker from "./IntervalPicker.svelte";
  import { intervalLabel } from "./intervals.js";
  import ListEditor from "./ListEditor.svelte";

  let { config = $bindable(), cfg, games, section = $bindable("general"), onCloudChanged, onSchedule, onOpenCustom, notify } = $props();

  const SECTIONS = [
    { id: "general", icon: "sliders" },
    { id: "schedule", icon: "clock" },
    { id: "appearance", icon: "palette" },
    { id: "storage", icon: "server" },
    { id: "retention", icon: "layers" },
    { id: "sources", icon: "folder" },
    { id: "filters", icon: "filter" },
    { id: "cloud", icon: "cloud" },
    { id: "manifest", icon: "book" },
    { id: "advanced", icon: "shield" },
  ];

  const STORES = ["steam", "otherWine", "heroic", "lutris", "epic", "gog", "gogGalaxy", "legendary", "faugus", "ea", "origin", "uplay", "microsoft", "prime", "otherHome", "otherLinux", "otherWindows", "otherMac", "other"];
  const PRESETS = [
    { id: "light", full: 1, differential: 0 },
    { id: "balanced", full: 3, differential: 0 },
    { id: "careful", full: 5, differential: 0 },
    { id: "deep", full: 3, differential: 7 },
  ];

  let languages = $state([]);
  let autostart = $state(false);
  let ui = $state({ steamGridDbKey: "", theme: "chronologie", closeToTray: true, providers: [], ignoredDiscoveries: [], igdbClientId: "", igdbClientSecret: "" });
  // Ordre conseillé, et activation par défaut d'un fournisseur apparu après coup.
  const PROVIDERS = [["steam", true], ["heroic", true], ["lutris", true], ["igdb", false], ["gog", true], ["steamgriddb", true], ["vndb", false]];
  let igdbState = $state("");
  let cloud = $state(null);
  let remoteForm = $state({ kind: "None", host: "", port: 21, username: "", password: "", url: "", provider: "Other", name: "" });
  let cloudBusy = $state(null);
  let syncPreview = $state(null);
  let perGamePick = $state("");

  const sameDirs = $derived(config.restore.path === config.backup.path);
  const retentionPreset = $derived(
    PRESETS.find((p) => p.full === config.backup.retention.full && p.differential === config.backup.retention.differential)?.id ?? "custom",
  );
  const overrides = $derived(config.customGames.filter((c) => c.retention));
  const remoteKind = $derived(cloud?.remote ? Object.keys(cloud.remote)[0] : "None");
  const rcloneUnsaved = $derived(
    config.apps.rclone.path !== cfg.config.apps.rclone.path || config.apps.rclone.arguments !== cfg.config.apps.rclone.arguments,
  );

  const timer = $derived(cfg.timer ?? {});
  const interval = $derived(timer.minutes ?? 60);
  let scheduleBusy = $state(false);

  async function changeSchedule(change) {
    scheduleBusy = true;
    try {
      onSchedule(await change());
      notify(t("toast.saved"));
    } catch (e) {
      notify(String(e), "warn");
    } finally {
      scheduleBusy = false;
    }
  }

  const setSchedule = (enabled, minutes) => changeSchedule(() => api.setSchedule(enabled, minutes));

  let navEl;

  /** Flèches, Début et Fin pour passer d'une section à l'autre au clavier. */
  function navKey(e) {
    const buttons = [...navEl.querySelectorAll("button")];
    const i = buttons.indexOf(document.activeElement);
    if (i < 0) return;
    const j = { ArrowDown: i + 1, ArrowUp: i - 1, Home: 0, End: buttons.length - 1 }[e.key];
    if (j == null) return;
    e.preventDefault();
    buttons[(j + buttons.length) % buttons.length].focus();
  }

  onMount(async () => {
    navEl?.querySelector("button.active")?.focus();
    languages = await api.languages();
    autostart = await api.autostart();
    const saved = await api.uiSettings();
    ui = { ...ui, ...saved, theme: saved?.theme || "chronologie" };
    PROVIDERS.forEach(([id, enabled], i) => {
      if (!ui.providers.some((p) => p.id === id)) ui.providers.splice(Math.min(i, ui.providers.length), 0, { id, enabled });
    });
    cloud = await api.cloudStatus();
  });

  function setPreset(p) {
    config.backup.retention = { full: p.full, differential: p.differential };
  }
  function clampRetention(r) {
    r.full = Math.max(1, Math.min(255, Math.round(Number(r.full) || 1)));
    r.differential = Math.max(0, Math.min(255, Math.round(Number(r.differential) || 0)));
  }

  function setSameDirs(on) {
    if (on) config.restore.path = config.backup.path;
    else config.restore.path = cfg.config.restore.path !== config.backup.path ? cfg.config.restore.path : "";
  }

  function moveRoot(i, d) {
    const j = i + d;
    if (j < 0 || j >= config.roots.length) return;
    [config.roots[i], config.roots[j]] = [config.roots[j], config.roots[i]];
  }
  function setStore(root, store) {
    root.store = store;
    if (store === "lutris") root.database ??= null;
    else delete root.database;
  }
  /** Un chemin pris dans un préfixe Wine (…/drive_c/…) n'est pas une source : c'est le dossier de sauvegarde d'un jeu. */
  const insidePrefix = (path) => /\/drive_c(\/|$)/.test(path ?? "") && !/\/drive_c\/?$/.test(path ?? "");
  const prefixOf = (path) => path.slice(0, path.indexOf("/drive_c"));

  /** Transforme une source mal placée en jeu personnalisé qui sauvegarde ce dossier. */
  function rootToCustomGame(i) {
    const path = config.roots[i].path.replace(/\/+$/, "");
    const guess = path.split("/").pop().replace(/([a-z])([A-Z])/g, "$1 $2");
    let entry = config.customGames.find((g) => g.name === guess);
    if (!entry) {
      entry = { name: guess, integration: "extend", files: [], registry: [], installDir: [], winePrefix: [] };
      config.customGames.push(entry);
    }
    if (!entry.files.includes(path)) entry.files.push(path);
    config.roots.splice(i, 1);
    onOpenCustom(guess);
  }

  async function detectRoots() {
    const found = await api.detectRoots();
    const known = new Set(config.roots.map((r) => r.path));
    const fresh = found.filter((r) => !known.has(r.path));
    config.roots.push(...fresh);
    notify(fresh.length ? t("sources.detected", { n: fresh.length }) : t("sources.nothingNew"));
  }

  function addOverride() {
    if (!perGamePick) return;
    let entry = config.customGames.find((c) => c.name === perGamePick);
    if (!entry) {
      entry = { name: perGamePick, integration: "extend", files: [], registry: [], installDir: [], winePrefix: [] };
      config.customGames.push(entry);
    }
    entry.retention = { ...config.backup.retention };
    perGamePick = "";
  }
  function removeOverride(entry) {
    delete entry.retention;
    const empty = entry.integration === "extend" && !entry.files.length && !entry.registry.length && !entry.installDir.length && !entry.winePrefix.length && !entry.alias;
    if (empty) config.customGames.splice(config.customGames.indexOf(entry), 1);
  }

  async function saveUi() {
    await api.saveUiSettings($state.snapshot(ui));
  }
  function moveProvider(i, d) {
    const j = i + d;
    if (j < 0 || j >= ui.providers.length) return;
    [ui.providers[i], ui.providers[j]] = [ui.providers[j], ui.providers[i]];
    saveUi();
    clearArt(true);
  }
  function toggleProvider(p, on) {
    p.enabled = on;
    saveUi();
    clearArt(true);
  }
  async function checkIgdb() {
    igdbState = "checking";
    await saveUi();
    igdbState = (await api.checkIgdb(ui.igdbClientId, ui.igdbClientSecret)) ? "ok" : "fail";
    if (igdbState === "ok") clearArt(true);
  }
  async function showIgnored() {
    ui.ignoredDiscoveries = [];
    await saveUi();
    notify(t("meta.ignoredReset"));
  }

  function pickTheme(id) {
    ui.theme = id;
    applyTheme(id);
    saveUi();
  }
  async function clearArt(silent = false) {
    await api.clearArtwork();
    globalThis.__artEpoch = (globalThis.__artEpoch ?? 0) + 1;
    if (!silent) notify(t("art.cleared"));
  }

  function remotePayload() {
    const f = remoteForm;
    switch (f.kind) {
      case "Custom": return { Custom: { id: f.name.trim() } };
      case "Ftp":
      case "Smb": return { [f.kind]: { id: "", host: f.host.trim(), port: Number(f.port) || (f.kind === "Ftp" ? 21 : 445), username: f.username } };
      case "WebDav": return { WebDav: { id: "", url: f.url.trim(), username: f.username, provider: f.provider } };
      default: return { [f.kind]: { id: "" } };
    }
  }
  async function connectRemote() {
    cloudBusy = "connect";
    try {
      const saved = await api.cloudConfigure(remotePayload(), remoteForm.password || null);
      config.cloud.remote = saved.cloud.remote;
      remoteForm.password = "";
      cloud = await api.cloudStatus();
      await onCloudChanged?.();
      config.cloud.remote = saved.cloud.remote;
      notify(t("cloud.connected"));
    } catch (e) {
      notify(String(e), "warn");
    } finally {
      cloudBusy = null;
    }
  }
  async function disconnectRemote() {
    cloudBusy = "remove";
    try {
      await api.cloudRemove();
      config.cloud.remote = null;
      cloud = await api.cloudStatus();
      await onCloudChanged?.();
      config.cloud.remote = null;
    } catch (e) {
      notify(String(e), "warn");
    } finally {
      cloudBusy = null;
    }
  }
  async function previewSync(direction) {
    cloudBusy = direction;
    syncPreview = null;
    try {
      syncPreview = { direction, changes: await api.cloudSync(direction, true) };
    } catch (e) {
      notify(String(e), "warn");
    } finally {
      cloudBusy = null;
    }
  }
  async function runSync() {
    const direction = syncPreview.direction;
    cloudBusy = "run";
    try {
      await api.cloudSync(direction, false);
      notify(direction === "upload" ? t("cloud.uploaded") : t("cloud.downloaded"));
      syncPreview = null;
    } catch (e) {
      notify(String(e), "warn");
    } finally {
      cloudBusy = null;
    }
  }

  function manifestKind(m) {
    return "url" in m ? "remote" : "local";
  }
  function setManifestKind(list, i, kind) {
    const m = list[i];
    list[i] = kind === "remote" ? { url: "", enable: m.enable, integration: m.integration } : { path: "", enable: m.enable, integration: m.integration };
  }
</script>

<div class="settings">
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <nav class="subnav" aria-label={t("settings.title")} bind:this={navEl} onkeydown={navKey}>
    <h1>{t("settings.title")}</h1>
    {#each SECTIONS as s}
      <button class:active={section === s.id} tabindex={section === s.id ? 0 : -1} onclick={() => (section = s.id)} aria-current={section === s.id ? "page" : undefined}>
        <Icon name={s.icon} size={16} />{t(`settings.${s.id}`)}
      </button>
    {/each}
    <div class="sep"></div>
    <button tabindex="-1" onclick={onOpenCustom}><Icon name="games" size={16} />{t("menu.customGames")}</button>
  </nav>

  <div class="pane">
    {#if section === "general"}
      <header><h2>{t("settings.general")}</h2></header>
      <div class="card">
        <div class="field">
          <span class="label">{t("general.language")}</span>
          <select class="input" bind:value={config.language} aria-label={t("general.language")}>
            {#each languages as l}<option value={l.id}>{l.label.replace(/\s*\(\d+%\)\s*$/, "")} ({coverage(l.id)}%)</option>{/each}
          </select>
          <span class="help">{t("general.languageHelp")}</span>
        </div>
      </div>
      <div class="card">
        <Toggle checked={autostart} title={t("general.autostart")} help={t("general.autostartHelp")} onchange={async (on) => { try { await api.setAutostart(on); autostart = on; } catch (e) { notify(String(e), "warn"); autostart = !on; } }} />
        <Toggle checked={ui.closeToTray} title={t("general.tray")} help={t("general.trayHelp")} onchange={(on) => { ui.closeToTray = on; saveUi(); }} />
        <Toggle bind:checked={config.release.check} title={t("general.updates")} help={t("general.updatesHelp")} />
      </div>

    {:else if section === "schedule"}
      <header><h2>{t("settings.schedule")}</h2><p>{t("schedule.intro")}</p></header>
      {#if !timer.supported}
        <div class="card"><span class="help warn">{t("schedule.unsupported")}</span></div>
      {:else}
        <div class="card">
          <Toggle checked={!!timer.enabled} disabled={scheduleBusy} title={t("schedule.enable")} help={timer.enabled && timer.next ? t("footer.next", { when: relative(new Date(timer.next * 1000)) }) : ""} onchange={(on) => setSchedule(on, interval)} />
        </div>
        {#if timer.enabled}
          <div class="card">
            <h3>{t("schedule.every")}</h3>
            <IntervalPicker value={timer.minutes} label={t("schedule.every")} disabled={scheduleBusy} onpick={(m) => setSchedule(true, m)} />
          </div>
          <div class="card">
            <span class="help">{t("schedule.perGame")}</span>
            {#each Object.entries(timer.games ?? {}) as [name, own] (name)}
              <div class="override">
                <span class="name">{name}</span>
                <span class="mini">{own.minutes ? intervalLabel(own.minutes) : t("schedule.never")}</span>
                <button class="icon-btn" disabled={scheduleBusy} onclick={() => changeSchedule(() => api.setGameSchedule(name, null))} aria-label={t("schedule.reset")} title={t("schedule.reset")}><Icon name="close" size={14} /></button>
              </div>
            {/each}
          </div>
        {/if}
      {/if}

    {:else if section === "appearance"}
      <header><h2>{t("settings.appearance")}</h2><p>{t("appearance.intro")}</p></header>
      <div class="themes">
        {#each THEMES as th}
          <button class="theme" class:active={ui.theme === th.id} onclick={() => pickTheme(th.id)} aria-pressed={ui.theme === th.id}
            style="--tb:{th.colors.bg};--tr:{th.colors.raised};--tt:{th.colors.text};--ta:{th.colors.accent};--tc:{th.colors.changed};--tn:{th.colors.new};--tl:{th.colors['line-strong']}">
            <span class="preview">
              <span class="pv-side"><i></i><i></i><i></i></span>
              <span class="pv-main"><b></b><em></em><span class="pv-dots"><i></i><i></i><i></i></span></span>
            </span>
            <span class="theme-name">{th.name}{#if ui.theme === th.id}<Icon name="check" size={14} stroke={2.6} />{/if}</span>
          </button>
        {/each}
      </div>
      <div class="card">
        <h3>{t("meta.title")}</h3>
        <span class="help">{t("meta.help")}</span>
        <ol class="providers">
          {#each ui.providers as p, i (p.id)}
            <li>
              <div class="order">
                <button class="icon-btn" disabled={i === 0} onclick={() => moveProvider(i, -1)} aria-label={t("action.moveUp")}><Icon name="up" size={14} /></button>
                <button class="icon-btn" disabled={i === ui.providers.length - 1} onclick={() => moveProvider(i, 1)} aria-label={t("action.moveDown")}><Icon name="down" size={14} /></button>
              </div>
              <div class="grow">
                <Toggle checked={p.enabled} title={t(`provider.${p.id}`)} help={t(`provider.${p.id}Help`)} onchange={(on) => toggleProvider(p, on)} />
                {#if p.id === "steamgriddb" && p.enabled && !ui.steamGridDbKey.trim()}<span class="help warn">{t("provider.needsKey")}</span>{/if}
                {#if p.id === "igdb" && p.enabled && !(ui.igdbClientId.trim() && ui.igdbClientSecret.trim())}<span class="help warn">{t("provider.igdbNeedsKey")}</span>{/if}
              </div>
            </li>
          {/each}
        </ol>
        {#if ui.ignoredDiscoveries.length}
          <button class="btn btn-ghost btn-small" style="align-self:flex-start" onclick={showIgnored}>{t("meta.showIgnored", { n: ui.ignoredDiscoveries.length })}</button>
        {/if}
      </div>
      <div class="card">
        <div class="field">
          <span class="label"><Icon name="image" size={15} /> {t("art.title")}</span>
          <span class="help">{t("art.help")}</span>
          <div class="row-inline">
            <input class="input" type="password" bind:value={ui.steamGridDbKey} placeholder={t("art.keyPlaceholder")} aria-label={t("art.keyLabel")} autocomplete="off" spellcheck="false" />
            <button class="btn btn-ghost btn-small" onclick={async () => { await saveUi(); await clearArt(); }}>{t("action.apply")}</button>
          </div>
          <span class="help">{@html t("art.keyHelp")}</span>
        </div>
        <div class="field">
          <span class="label">{t("igdb.title")}</span>
          <div class="row-inline">
            <input class="input" bind:value={ui.igdbClientId} placeholder={t("igdb.clientId")} aria-label={t("igdb.clientId")} autocomplete="off" spellcheck="false" />
            <input class="input" type="password" bind:value={ui.igdbClientSecret} placeholder={t("igdb.secret")} aria-label={t("igdb.secret")} autocomplete="off" spellcheck="false" />
            <button class="btn btn-ghost btn-small" disabled={igdbState === "checking"} onclick={checkIgdb}>{t("igdb.check")}</button>
          </div>
          {#if igdbState === "ok"}<span class="help ok">{t("igdb.ok")}</span>{:else if igdbState === "fail"}<span class="help warn">{t("igdb.fail")}</span>{/if}
          <span class="help">{t("igdb.help")}</span>
        </div>
        <button class="btn btn-ghost btn-small" style="align-self:flex-start" onclick={clearArt}><Icon name="refresh" size={14} />{t("art.clear")}</button>
      </div>

    {:else if section === "storage"}
      <header><h2>{t("settings.storage")}</h2></header>
      <div class="card">
        <div class="field">
          <span class="label">{t("storage.backupDir")}</span>
          <PathField bind:value={config.backup.path} label={t("storage.backupDir")} />
          <span class="help">{t("storage.backupDirHelp")}</span>
        </div>
        <Toggle checked={sameDirs} title={t("storage.sameDir")} help={t("storage.sameDirHelp")} onchange={setSameDirs} />
        {#if !sameDirs}
          <div class="field">
            <span class="label">{t("storage.restoreDir")}</span>
            <PathField bind:value={config.restore.path} label={t("storage.restoreDir")} />
            <span class="help warn">{t("storage.differentWarn")}</span>
          </div>
        {/if}
      </div>
      <div class="card">
        <div class="field">
          <span class="label">{t("storage.format")}</span>
          <div class="segmented" role="radiogroup" aria-label={t("storage.format")}>
            <button role="radio" aria-checked={config.backup.format.chosen === "simple"} onclick={() => (config.backup.format.chosen = "simple")}>{t("storage.simple")}</button>
            <button role="radio" aria-checked={config.backup.format.chosen === "zip"} onclick={() => (config.backup.format.chosen = "zip")}>{t("storage.zip")}</button>
          </div>
          <span class="help">{config.backup.format.chosen === "zip" ? t("storage.zipHelp") : t("storage.simpleHelp")}</span>
        </div>
        {#if config.backup.format.chosen === "zip"}
          <div class="grid2">
            <div class="field">
              <span class="label">{t("storage.compression")}</span>
              <select class="input" bind:value={config.backup.format.zip.compression}>
                <option value="none">{t("storage.compNone")}</option>
                <option value="deflate">Deflate</option>
                <option value="bzip2">Bzip2</option>
                <option value="zstd">Zstd</option>
              </select>
            </div>
            {#if config.backup.format.zip.compression !== "none"}
              {@const comp = config.backup.format.zip.compression}
              <div class="field">
                <span class="label">{t("storage.level")} · {config.backup.format.compression[comp].level}</span>
                <input type="range" min={comp === "zstd" ? -7 : 1} max={comp === "zstd" ? 22 : 9} bind:value={config.backup.format.compression[comp].level} aria-label={t("storage.level")} />
              </div>
            {/if}
          </div>
        {/if}
        <Toggle bind:checked={config.backup.onlyConstructive} title={t("storage.onlyConstructive")} help={t("storage.onlyConstructiveHelp")} />
      </div>

    {:else if section === "retention"}
      <header><h2>{t("settings.retention")}</h2><p>{t("retention.intro")}</p></header>
      <div class="presets" role="radiogroup" aria-label={t("settings.retention")}>
        {#each PRESETS as p}
          <button class="preset" role="radio" aria-checked={retentionPreset === p.id} onclick={() => setPreset(p)}>
            <span class="bars" aria-hidden="true">
              {#each Array(p.full) as _}<i class="full"></i>{/each}{#each Array(Math.min(p.differential, 8)) as _}<i class="diff"></i>{/each}
            </span>
            <b>{t(`retention.${p.id}`)}</b>
            <span>{t(`retention.${p.id}Help`)}</span>
          </button>
        {/each}
        <button class="preset" role="radio" aria-checked={retentionPreset === "custom"} onclick={() => document.getElementById("retention-full")?.focus()}>
          <span class="bars" aria-hidden="true"><i class="full"></i><i class="diff"></i><i class="q">?</i></span>
          <b>{t("retention.custom")}</b>
          <span>{t("retention.customHelp")}</span>
        </button>
      </div>
      <div class="card">
        <div class="grid2">
          <div class="field">
            <span class="label">{t("retention.full")}</span>
            <div class="stepper">
              <button class="icon-btn" aria-label="−" disabled={config.backup.retention.full <= 1} onclick={() => config.backup.retention.full--}><Icon name="minus" size={14} /></button>
              <input id="retention-full" class="input" type="number" min="1" max="255" bind:value={config.backup.retention.full} onchange={() => clampRetention(config.backup.retention)} aria-label={t("retention.full")} />
              <button class="icon-btn" aria-label="+" disabled={config.backup.retention.full >= 255} onclick={() => config.backup.retention.full++}><Icon name="plus" size={14} /></button>
            </div>
            <span class="help">{t("retention.fullHelp")}</span>
          </div>
          <div class="field">
            <span class="label">{t("retention.differential")}</span>
            <div class="stepper">
              <button class="icon-btn" aria-label="−" disabled={config.backup.retention.differential <= 0} onclick={() => config.backup.retention.differential--}><Icon name="minus" size={14} /></button>
              <input class="input" type="number" min="0" max="255" bind:value={config.backup.retention.differential} onchange={() => clampRetention(config.backup.retention)} aria-label={t("retention.differential")} />
              <button class="icon-btn" aria-label="+" disabled={config.backup.retention.differential >= 255} onclick={() => config.backup.retention.differential++}><Icon name="plus" size={14} /></button>
            </div>
            <span class="help">{t("retention.differentialHelp")}</span>
          </div>
        </div>
      </div>
      <div class="card">
        <h3>{t("retention.perGame")}</h3>
        <span class="help">{t("retention.perGameHelp")}</span>
        {#each overrides as entry (entry.name)}
          <div class="override">
            <span class="name">{entry.name}</span>
            <label class="mini">{t("retention.fullShort")}<input class="input" type="number" min="1" max="255" bind:value={entry.retention.full} onchange={() => clampRetention(entry.retention)} /></label>
            <label class="mini">{t("retention.diffShort")}<input class="input" type="number" min="0" max="255" bind:value={entry.retention.differential} onchange={() => clampRetention(entry.retention)} /></label>
            <button class="icon-btn danger" onclick={() => removeOverride(entry)} title={t("action.remove")} aria-label={t("action.remove")}><Icon name="trash" size={16} /></button>
          </div>
        {/each}
        <div class="row-inline">
          <select class="input" bind:value={perGamePick} aria-label={t("retention.pickGame")}>
            <option value="">{t("retention.pickGame")}</option>
            {#each games.filter((g) => !overrides.some((o) => o.name === g.name)) as g}<option value={g.name}>{g.display}</option>{/each}
          </select>
          <button class="btn btn-ghost btn-small" disabled={!perGamePick} onclick={addOverride}><Icon name="plus" size={14} />{t("action.add")}</button>
        </div>
      </div>

    {:else if section === "sources"}
      <header>
        <h2>{t("settings.sources")}</h2><p>{t("sources.intro")}</p>
      </header>
      <div class="card">
        {#each config.roots as root, i (i)}
          <div class="root">
            <div class="order">
              <button class="icon-btn" disabled={i === 0} onclick={() => moveRoot(i, -1)} aria-label={t("action.moveUp")}><Icon name="up" size={14} /></button>
              <button class="icon-btn" disabled={i === config.roots.length - 1} onclick={() => moveRoot(i, 1)} aria-label={t("action.moveDown")}><Icon name="down" size={14} /></button>
            </div>
            <div class="root-main">
              <select class="input store" value={root.store} onchange={(e) => setStore(root, e.currentTarget.value)} aria-label={t("sources.store")}>
                {#each STORES as s}<option value={s}>{t(`store.${s}`)}</option>{/each}
              </select>
              <div class="root-path">
                <PathField bind:value={root.path} label={t("sources.path")} onremove={() => config.roots.splice(i, 1)} />
              </div>
              {#if insidePrefix(root.path)}
                <div class="root-path wide misplaced">
                  <Icon name="warn" size={15} />
                  <span>{t("sources.insidePrefix")}</span>
                  <span class="fixes">
                    <button class="btn btn-ghost btn-small" onclick={() => rootToCustomGame(i)}>{t("sources.makeCustom")}</button>
                    <button class="btn btn-ghost btn-small" onclick={() => (root.path = prefixOf(root.path))}>{t("sources.usePrefix")}</button>
                  </span>
                </div>
              {/if}
              {#if root.store === "lutris"}
                <div class="root-path wide">
                  <PathField bind:value={root.database} file label="pga.db" placeholder={t("sources.lutrisDb")} />
                </div>
              {/if}
            </div>
          </div>
        {/each}
        <div class="row-inline">
          <button class="btn btn-ghost btn-small" onclick={() => config.roots.push({ store: "otherWine", path: "" })}><Icon name="plus" size={14} />{t("sources.add")}</button>
          <button class="btn btn-ghost btn-small" onclick={detectRoots}><Icon name="sparkle" size={14} />{t("sources.detect")}</button>
        </div>
        <span class="help">{t("sources.globHelp")}</span>
      </div>
      <div class="card">
        <h3>{t("sources.redirects")}</h3>
        <span class="help">{t("sources.redirectsHelp")}</span>
        {#each config.redirects as r, i (i)}
          <div class="redirect">
            <select class="input" bind:value={r.kind} aria-label={t("sources.redirectKind")}>
              <option value="backup">{t("sources.rBackup")}</option>
              <option value="restore">{t("sources.rRestore")}</option>
              <option value="bidirectional">{t("sources.rBoth")}</option>
            </select>
            <input class="input" bind:value={r.source} placeholder={t("sources.rSource")} aria-label={t("sources.rSource")} />
            <Icon name="down" size={14} />
            <input class="input" bind:value={r.target} placeholder={t("sources.rTarget")} aria-label={t("sources.rTarget")} />
            <button class="icon-btn danger" onclick={() => config.redirects.splice(i, 1)} aria-label={t("action.remove")}><Icon name="trash" size={16} /></button>
          </div>
        {/each}
        <button class="btn btn-ghost btn-small" style="align-self:flex-start" onclick={() => config.redirects.push({ kind: "restore", source: "", target: "" })}><Icon name="plus" size={14} />{t("sources.addRedirect")}</button>
      </div>

    {:else if section === "filters"}
      <header><h2>{t("settings.filters")}</h2></header>
      <div class="card">
        <Toggle bind:checked={config.backup.filter.excludeStoreScreenshots} title={t("filters.screenshots")} help={t("filters.screenshotsHelp")} />
        <Toggle bind:checked={config.backup.filter.cloud.exclude} title={t("filters.cloudGames")} help={t("filters.cloudGamesHelp")} />
        {#if config.backup.filter.cloud.exclude}
          <div class="chips-row">
            {#each ["epic", "gog", "origin", "steam", "uplay"] as k}
              <button class="chip-toggle" aria-pressed={config.backup.filter.cloud[k]} onclick={() => (config.backup.filter.cloud[k] = !config.backup.filter.cloud[k])}>{t(`store.${k}`)}</button>
            {/each}
          </div>
        {/if}
      </div>
      <div class="card">
        <h3>{t("filters.ignoredPaths")}</h3>
        <span class="help">{t("filters.ignoredPathsHelp")}</span>
        <ListEditor bind:items={config.backup.filter.ignoredPaths} placeholder={t("filters.pathPlaceholder")} />
      </div>
      <div class="card">
        <h3>{t("filters.ignoredGames")}</h3>
        <span class="help">{t("filters.ignoredGamesHelp")}</span>
        <div class="chips-row">
          {#each games as g (g.name)}
            {@const off = config.backup.ignoredGames.includes(g.name)}
            <button class="chip-toggle" class:off aria-pressed={!off}
              onclick={() => (config.backup.ignoredGames = off ? config.backup.ignoredGames.filter((n) => n !== g.name) : [...config.backup.ignoredGames, g.name])}>{g.display}</button>
          {/each}
        </div>
      </div>

    {:else if section === "cloud"}
      <header><h2>{t("settings.cloud")}</h2><p>{t("cloud.intro")}</p></header>
      <div class="card">
        <div class="field">
          <span class="label">rclone</span>
          <PathField bind:value={config.apps.rclone.path} file label="rclone" />
          <input class="input" bind:value={config.apps.rclone.arguments} placeholder={t("cloud.args")} aria-label={t("cloud.args")} spellcheck="false" />
          {#if cloud && !cloud.rcloneAvailable}<span class="help warn">{t("cloud.noRclone")}</span>{/if}
          {#if rcloneUnsaved}<span class="help warn">{t("cloud.saveFirst")}</span>{/if}
        </div>
      </div>
      <div class="card">
        <h3>{t("cloud.remote")}</h3>
        {#if cloud?.remote}
          <div class="remote-on">
            <span class="dot-ok"></span>
            <span class="grow"><b>{t(`cloud.kind.${remoteKind}`)}</b>{#if cloud.description}<span class="help"> · {cloud.description}</span>{/if}</span>
            <button class="btn btn-ghost btn-small" disabled={!!cloudBusy} onclick={disconnectRemote}>{t("cloud.disconnect")}</button>
          </div>
          {#if cloud.problem}<span class="help warn">{cloud.problem}</span>{/if}
        {:else}
          <div class="field">
            <select class="input" bind:value={remoteForm.kind} aria-label={t("cloud.remote")}>
              {#each ["None", "Box", "Dropbox", "GoogleDrive", "OneDrive", "Ftp", "Smb", "WebDav", "Custom"] as k}<option value={k}>{t(`cloud.kind.${k}`)}</option>{/each}
            </select>
            {#if ["Box", "Dropbox", "GoogleDrive", "OneDrive"].includes(remoteForm.kind)}
              <span class="help">{t("cloud.oauthHelp")}</span>
            {:else if remoteForm.kind === "Ftp" || remoteForm.kind === "Smb"}
              <div class="grid2">
                <input class="input" bind:value={remoteForm.host} placeholder={t("cloud.host")} aria-label={t("cloud.host")} />
                <input class="input" type="number" bind:value={remoteForm.port} placeholder={t("cloud.port")} aria-label={t("cloud.port")} />
                <input class="input" bind:value={remoteForm.username} placeholder={t("cloud.username")} aria-label={t("cloud.username")} />
                <input class="input" type="password" bind:value={remoteForm.password} placeholder={t("cloud.password")} aria-label={t("cloud.password")} autocomplete="off" />
              </div>
            {:else if remoteForm.kind === "WebDav"}
              <input class="input" bind:value={remoteForm.url} placeholder="https://…" aria-label="URL" />
              <div class="grid2">
                <input class="input" bind:value={remoteForm.username} placeholder={t("cloud.username")} aria-label={t("cloud.username")} />
                <input class="input" type="password" bind:value={remoteForm.password} placeholder={t("cloud.password")} aria-label={t("cloud.password")} autocomplete="off" />
              </div>
              <select class="input" bind:value={remoteForm.provider} aria-label={t("cloud.provider")}>
                {#each ["Other", "Nextcloud", "Owncloud", "Sharepoint", "SharepointNtlm"] as p}<option value={p}>{p === "Other" ? t("cloud.kind.Custom") : p}</option>{/each}
              </select>
            {:else if remoteForm.kind === "Custom"}
              <input class="input" bind:value={remoteForm.name} placeholder={t("cloud.remoteName")} aria-label={t("cloud.remoteName")} />
              <span class="help">{t("cloud.customHelp")}</span>
            {/if}
            {#if remoteForm.kind !== "None"}
              <button class="btn btn-primary btn-small" style="align-self:flex-start" disabled={!!cloudBusy || rcloneUnsaved || !cloud?.rcloneAvailable} onclick={connectRemote}>
                {#if cloudBusy === "connect"}<span class="spin" style="display:inline-flex"><Icon name="loader" size={14} /></span>{/if}{t("cloud.connect")}
              </button>
            {/if}
          </div>
        {/if}
      </div>
      <div class="card">
        <div class="field">
          <span class="label">{t("cloud.folder")}</span>
          <input class="input" bind:value={config.cloud.path} aria-label={t("cloud.folder")} spellcheck="false" />
        </div>
        <Toggle bind:checked={config.cloud.synchronize} title={t("cloud.sync")} help={t("cloud.syncHelp")} />
        {#if cloud?.ready}
          <div class="row-inline">
            <button class="btn btn-ghost btn-small" disabled={!!cloudBusy} onclick={() => previewSync("upload")}><Icon name="upload" size={14} />{t("cloud.upload")}</button>
            <button class="btn btn-ghost btn-small" disabled={!!cloudBusy} onclick={() => previewSync("download")}><Icon name="download" size={14} />{t("cloud.download")}</button>
            {#if cloudBusy === "upload" || cloudBusy === "download"}<span class="spin" style="display:inline-flex"><Icon name="loader" size={14} /></span>{/if}
          </div>
          {#if syncPreview}
            <div class="sync-preview">
              <b>{syncPreview.changes.length ? t("cloud.previewCount", { n: syncPreview.changes.length }) : t("cloud.inSync")}</b>
              {#if syncPreview.changes.length}
                <ul>{#each syncPreview.changes.slice(0, 40) as c}<li><span class="sym">{c.change === "New" ? "+" : c.change === "Removed" ? "−" : "~"}</span>{c.path}</li>{/each}</ul>
                <div class="row-inline">
                  <button class="btn btn-ghost btn-small" onclick={() => (syncPreview = null)}>{t("action.cancel")}</button>
                  <button class="btn btn-primary btn-small" disabled={!!cloudBusy} onclick={runSync}>{syncPreview.direction === "upload" ? t("cloud.confirmUpload") : t("cloud.confirmDownload")}</button>
                </div>
              {/if}
            </div>
          {/if}
        {/if}
      </div>

    {:else if section === "manifest"}
      <header><h2>{t("settings.manifest")}</h2><p>{t("manifest.intro")}</p></header>
      <div class="card">
        <Toggle bind:checked={config.manifest.enable} title={t("manifest.primary")} help={config.manifest.url ?? "github.com/mtkennerly/ludusavi-manifest"} />
      </div>
      <div class="card">
        <h3>{t("manifest.secondary")}</h3>
        <span class="help">{t("manifest.secondaryHelp")}</span>
        {#each config.manifest.secondary ?? [] as m, i (i)}
          <div class="secondary">
            <input type="checkbox" bind:checked={m.enable} aria-label={t("label.enabled")} />
            <select class="input kind" value={manifestKind(m)} onchange={(e) => setManifestKind(config.manifest.secondary, i, e.currentTarget.value)} aria-label={t("manifest.kind")}>
              <option value="remote">URL</option>
              <option value="local">{t("manifest.file")}</option>
            </select>
            <div class="grow">
              {#if manifestKind(m) === "remote"}
                <input class="input" style="width:100%" bind:value={m.url} placeholder="https://…/manifest.yaml" aria-label="URL" />
              {:else}
                <PathField bind:value={m.path} file label={t("manifest.file")} />
              {/if}
            </div>
            <button class="icon-btn danger" onclick={() => config.manifest.secondary.splice(i, 1)} aria-label={t("action.remove")}><Icon name="trash" size={16} /></button>
          </div>
        {/each}
        <button class="btn btn-ghost btn-small" style="align-self:flex-start" onclick={() => (config.manifest.secondary = [...(config.manifest.secondary ?? []), { url: "", enable: true, integration: "extend" }])}><Icon name="plus" size={14} />{t("manifest.add")}</button>
      </div>

    {:else if section === "advanced"}
      <header><h2>{t("settings.advanced")}</h2></header>
      <div class="card">
        <Toggle checked={config.runtime.threads != null} title={t("advanced.threads")} help={t("advanced.threadsHelp")} onchange={(on) => (config.runtime.threads = on ? 4 : null)} />
        {#if config.runtime.threads != null}
          <input class="input" style="width:120px" type="number" min="1" max="256" bind:value={config.runtime.threads} aria-label={t("advanced.threads")} />
        {/if}
        <div class="field">
          <span class="label">{t("advanced.network")}</span>
          <select class="input" bind:value={config.runtime.networkSecurity}>
            <option value="safe">{t("advanced.netSafe")}</option>
            <option value="unsafe">{t("advanced.netUnsafe")}</option>
          </select>
        </div>
      </div>
      <div class="card">
        <h3>{t("advanced.files")}</h3>
        <dl>
          <dt>config.yaml</dt><dd><button class="link" onclick={() => api.openPath(cfg.configPath)}>{shortPath(cfg.configPath)}</button></dd>
        </dl>
      </div>
    {/if}
  </div>
</div>

<style>
  .settings { display: flex; min-height: 100%; }
  .subnav { width: 236px; flex: none; padding: 28px 14px; border-right: 1px solid var(--line); display: flex; flex-direction: column; gap: 2px; position: sticky; top: 0; align-self: flex-start; }
  .subnav h1 { margin: 0 10px 18px; font-family: var(--display); font-size: 26px; font-weight: 600; letter-spacing: -0.02em; }
  .subnav button { display: flex; align-items: center; gap: 10px; height: 38px; padding: 0 10px; border-radius: 9px; text-align: left; color: var(--text-2); font-size: 13.5px; }
  .subnav button:hover { background: var(--hover); color: var(--text); }
  .subnav button.active { background: var(--accent-soft); color: var(--accent); font-weight: 600; }
  .subnav .sep { height: 1px; background: var(--line); margin: 8px 10px; }
  .pane { flex: 1; min-width: 0; padding: 32px clamp(20px, 3vw, 40px) 100px; max-width: 860px; display: flex; flex-direction: column; gap: 16px; }
  header h2 { margin: 0; font-family: var(--display); font-size: 24px; font-weight: 600; }
  header p { margin: 6px 0 0; color: var(--muted); line-height: 1.5; }
  .card { padding: 18px 20px; border-radius: 16px; background: var(--raised); display: flex; flex-direction: column; gap: 12px; }
  .card h3 { margin: 0; font-size: 15px; font-weight: 600; }
  .help.warn { color: var(--changed); }
  .label { display: inline-flex; align-items: center; gap: 6px; }
  .grid2 { display: grid; grid-template-columns: repeat(auto-fit, minmax(200px, 1fr)); gap: 12px; }
  .grow { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 6px; }
  .link { color: var(--accent); font-size: 12.5px; font-weight: 600; text-align: left; }
  .link:hover { text-decoration: underline; }

  .segmented { display: inline-flex; padding: 3px; border-radius: 10px; background: var(--bg); border: 1px solid var(--line-strong); align-self: flex-start; }
  .segmented button { height: 32px; padding: 0 14px; border-radius: 7px; font-size: 13px; color: var(--muted); }
  .segmented button[aria-checked="true"] { background: var(--accent-soft); color: var(--accent); font-weight: 600; }

  .themes { display: grid; grid-template-columns: repeat(auto-fill, minmax(170px, 1fr)); gap: 12px; }
  .theme { display: flex; flex-direction: column; gap: 8px; padding: 8px; border-radius: 14px; border: 2px solid transparent; background: var(--raised); text-align: left; }
  .theme:hover { border-color: var(--line-strong); }
  .theme.active { border-color: var(--accent); }
  .preview { display: flex; height: 84px; border-radius: 9px; overflow: hidden; background: var(--tb); border: 1px solid var(--tl); }
  .pv-side { width: 34%; background: var(--tr); display: flex; flex-direction: column; gap: 5px; padding: 8px 6px; }
  .pv-side i { height: 7px; border-radius: 3px; background: var(--tl); }
  .pv-side i:first-child { background: var(--ta); opacity: .55; }
  .pv-main { flex: 1; padding: 10px; display: flex; flex-direction: column; gap: 6px; }
  .pv-main b { height: 10px; width: 70%; border-radius: 3px; background: var(--tt); }
  .pv-main em { height: 14px; width: 45%; border-radius: 4px; background: var(--ta); }
  .pv-dots { display: flex; gap: 4px; margin-top: auto; }
  .pv-dots i { width: 9px; height: 9px; border-radius: 50%; background: var(--tc); }
  .pv-dots i:nth-child(2) { background: var(--tn); }
  .pv-dots i:nth-child(3) { background: var(--ta); }
  .theme-name { display: flex; align-items: center; justify-content: space-between; padding: 0 4px 2px; font-size: 13px; font-weight: 600; color: var(--text); }
  .theme-name :global(svg) { color: var(--accent); }

  .help.ok { color: var(--ok, var(--accent)); }
  .providers { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; }
  .providers li { display: flex; align-items: center; gap: 8px; border-bottom: 1px solid var(--line); }
  .providers li:last-child { border-bottom: 0; }
  .presets { display: grid; grid-template-columns: repeat(auto-fill, minmax(150px, 1fr)); gap: 10px; }
  .preset { display: flex; flex-direction: column; gap: 6px; padding: 14px; border-radius: 14px; background: var(--raised); border: 2px solid transparent; text-align: left; }
  .preset:hover { border-color: var(--line-strong); }
  .preset[aria-checked="true"] { border-color: var(--accent); }
  .preset b { font-size: 14px; }
  .preset > span:last-child { font-size: 12px; color: var(--muted); line-height: 1.4; }
  .bars { display: flex; gap: 3px; height: 18px; align-items: flex-end; margin-bottom: 4px; }
  .bars i { width: 7px; border-radius: 2px; }
  .bars .full { height: 18px; background: var(--accent); }
  .bars .diff { height: 10px; background: var(--new); }
  .bars .q { height: 18px; width: auto; font-style: normal; font-size: 12px; color: var(--muted); }
  .stepper { display: flex; align-items: center; gap: 6px; }
  .stepper .input { width: 80px; text-align: center; }
  .override { display: flex; align-items: center; gap: 10px; }
  .override .name { flex: 1; font-weight: 600; }
  .mini { display: flex; align-items: center; gap: 6px; font-size: 12px; color: var(--muted); }
  .mini .input { width: 64px; height: 32px; text-align: center; }

  .root { display: flex; gap: 8px; align-items: flex-start; padding: 6px 0; border-bottom: 1px solid var(--line); }
  .root:last-of-type { border-bottom: 0; }
  .order { display: flex; flex-direction: column; }
  .order .icon-btn { height: 19px; }
  .root-main { flex: 1; min-width: 0; display: flex; flex-wrap: wrap; gap: 8px; }
  .store { width: 160px; flex: none; }
  .root-path { flex: 1 1 260px; min-width: 0; }
  .root-path.wide { flex-basis: 100%; }
  .misplaced { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; padding: 10px 12px; border-radius: 10px; background: var(--warn-soft); color: var(--warn-text); font-size: 12.5px; line-height: 1.45; }
  .misplaced > span:nth-child(2) { flex: 1 1 260px; }
  .misplaced .fixes { display: flex; gap: 6px; flex-wrap: wrap; }
  .redirect { display: grid; grid-template-columns: minmax(120px, 150px) 1fr 16px 1fr 34px; gap: 8px; align-items: center; color: var(--muted); }
  .redirect :global(svg) { transform: rotate(-90deg); }

  .chips-row { display: flex; flex-wrap: wrap; gap: 8px; }
  .chip-toggle { height: 32px; padding: 0 12px; border-radius: 16px; border: 1px solid var(--line-strong); font-size: 13px; color: var(--muted); }
  .chip-toggle[aria-pressed="true"] { background: var(--accent-soft); border-color: var(--accent); color: var(--accent); font-weight: 600; }
  .chip-toggle.off { text-decoration: line-through; }

  .remote-on { display: flex; align-items: center; gap: 12px; }
  .dot-ok { width: 9px; height: 9px; border-radius: 50%; background: var(--accent); flex: none; }
  .sync-preview { padding: 12px 14px; border-radius: 12px; background: var(--bg); display: flex; flex-direction: column; gap: 10px; font-size: 13px; }
  .sync-preview ul { list-style: none; margin: 0; padding: 0; max-height: 200px; overflow: auto; display: flex; flex-direction: column; gap: 4px; color: var(--text-2); }
  .sync-preview .sym { display: inline-block; width: 16px; color: var(--changed); font-weight: 700; }
  .secondary { display: flex; gap: 8px; align-items: center; }
  .secondary .kind { width: 110px; flex: none; }
  dl { margin: 0; display: grid; grid-template-columns: max-content 1fr; gap: 8px 16px; font-size: 13px; }
  dt { color: var(--muted); }
  dd { margin: 0; }
  input[type="range"] { accent-color: var(--accent); }
  input[type="checkbox"] { accent-color: var(--accent); width: 18px; height: 18px; }
</style>
