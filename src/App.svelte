<script>
  import { onMount } from "svelte";
  import { api, buildGames, formatBytes, relative, shortPath } from "./lib/api.js";
  import Cover from "./lib/Cover.svelte";
  import Icon from "./lib/Icon.svelte";
  import GameDetail from "./lib/GameDetail.svelte";
  import Settings from "./lib/Settings.svelte";
  import RestoreDialog from "./lib/RestoreDialog.svelte";

  let cfg = $state(null);
  let backupDirs = $state(null);
  let scanResult = $state(null);
  let meta = $state({});
  let scanning = $state(false);
  let error = $state(null);
  let view = $state("games");
  let selected = $state(null);
  let query = $state("");
  let busy = $state(null); // { label }
  let toast = $state(null);
  let restoring = $state(null); // { game, entry }
  let now = $state(new Date());
  let searchEl;

  const games = $derived(buildGames(scanResult, backupDirs, meta, cfg?.config));
  const filtered = $derived(
    query.trim() ? games.filter((g) => g.display.toLowerCase().includes(query.trim().toLowerCase())) : games,
  );
  const groups = $derived([
    { id: "changed", title: "À sauvegarder", tone: "changed", items: filtered.filter((g) => g.status.key === "changed" || g.status.key === "new") },
    { id: "pending", title: "En cours d'analyse", items: filtered.filter((g) => g.status.key === "pending") },
    { id: "ok", title: "À jour", items: filtered.filter((g) => g.status.key === "ok") },
    { id: "absent", title: "Sauvegardés, absents de ce PC", items: filtered.filter((g) => g.status.key === "absent") },
    { id: "off", title: "Désactivés", items: filtered.filter((g) => g.status.key === "off") },
  ].filter((g) => g.items.length));
  const flat = $derived(groups.flatMap((g) => g.items));
  const current = $derived(games.find((g) => g.name === selected) ?? null);
  const pendingBackup = $derived(games.filter((g) => g.status.key === "changed" || g.status.key === "new"));
  const totalBytes = $derived(games.reduce((t, g) => t + g.bytes, 0));
  const nextRun = $derived(cfg?.timer?.NextElapseUSecRealtime ? new Date(cfg.timer.NextElapseUSecRealtime * 1000) : null);
  const lastRun = $derived(cfg?.timer?.LastTriggerUSec ? new Date(cfg.timer.LastTriggerUSec * 1000) : null);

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

  async function runScan() {
    scanning = true;
    try {
      scanResult = await api.scan();
      await loadMeta();
    } catch (e) {
      error = String(e);
    } finally {
      scanning = false;
    }
  }

  async function refresh() {
    error = null;
    try {
      cfg = await api.config();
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
    busy = { label: names.length === 1 ? `Sauvegarde de ${names[0]}…` : `Sauvegarde de ${names.length} jeux…` };
    try {
      const out = await api.backUp(names);
      const failed = out?.errors?.someGamesFailed;
      notify(failed ? "Sauvegarde terminée avec des erreurs" : `${names.length === 1 ? names[0] : names.length + " jeux"} sauvegardé${names.length > 1 ? "s" : ""}`, failed ? "warn" : "ok");
      cfg = await api.config();
      await loadBackups();
      await runScan();
    } catch (e) {
      notify(String(e), "warn");
    } finally {
      busy = null;
    }
  }

  async function restored(name) {
    restoring = null;
    notify(`${name} restauré`);
    await runScan();
  }

  function onKey(e) {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "f") {
      e.preventDefault();
      view = "games";
      setTimeout(() => searchEl?.focus());
      return;
    }
    if (e.key === "F5" || ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "r")) {
      e.preventDefault();
      refresh();
      return;
    }
    if (view !== "games" || restoring || (e.target.tagName === "INPUT" && !["ArrowDown", "ArrowUp"].includes(e.key))) return;
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      const i = flat.findIndex((g) => g.name === selected);
      const next = flat[Math.max(0, Math.min(flat.length - 1, i + (e.key === "ArrowDown" ? 1 : -1)))];
      if (next) {
        selected = next.name;
        document.getElementById(`game-${CSS.escape(next.name)}`)?.scrollIntoView({ block: "nearest" });
      }
    }
  }

  onMount(() => {
    refresh();
    const t = setInterval(() => (now = new Date()), 30000);
    return () => clearInterval(t);
  });
</script>

<svelte:window onkeydown={onKey} />

<div class="shell">
  <aside aria-label="Jeux">
    <div class="top">
      <div class="brand-row">
        <span class="brand">Ludusavi</span>
        <nav aria-label="Sections" class="tabs">
          <button class:active={view === "games"} onclick={() => (view = "games")}>Jeux</button>
          <button class:active={view === "settings"} onclick={() => (view = "settings")}>Réglages</button>
        </nav>
      </div>
      <label class="search">
        <Icon name="search" size={15} />
        <input bind:this={searchEl} bind:value={query} placeholder="Filtrer {games.length} jeux" aria-label="Filtrer les jeux" onfocus={() => (view = "games")} />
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
                  {g.changes.length} fichier{g.changes.length > 1 ? "s" : ""} · {relative(g.lastBackup, now)}
                {:else if g.lastBackup}
                  {relative(g.lastBackup, now)}
                {:else}
                  Jamais sauvegardé
                {/if}
              </span>
            </span>
            {#if g.status.key === "changed"}<span class="dot changed" title="Modifié"></span>{/if}
            {#if g.status.key === "new"}<span class="dot new" title="Nouveau"></span>{/if}
          </button>
        {/each}
      {/each}
      {#if scanning}
        <div class="scan-note"><span class="spin"><Icon name="loader" size={14} /></span>Analyse des sauvegardes sur ce PC…</div>
      {/if}
    </div>

    <footer>
      <div class="status-line">
        <span class="dot" class:ok={cfg?.timer?.ActiveState === "active"}></span>
        <span>
          {#if cfg?.timer?.ActiveState === "active" && nextRun}
            Prochaine sauvegarde {relative(nextRun, now)}
          {:else}
            Sauvegarde automatique inactive
          {/if}
          <small title={cfg?.backupPath}>{shortPath(cfg?.backupPath ?? "")} · {formatBytes(totalBytes)}</small>
        </span>
      </div>
      <button class="btn btn-primary" style="width:100%;justify-content:center" disabled={!pendingBackup.length || !!busy} onclick={() => backUp(pendingBackup.map((g) => g.name))}>
        <Icon name="save" size={16} stroke={2.4} />
        {pendingBackup.length ? `Sauvegarder ${pendingBackup.length} modifié${pendingBackup.length > 1 ? "s" : ""}` : "Tout est à jour"}
      </button>
    </footer>
  </aside>

  <main>
    {#if error}
      <div class="error-banner"><Icon name="warn" /> {error} <button class="btn btn-ghost btn-small" onclick={refresh}>Réessayer</button></div>
    {/if}
    {#if view === "settings"}
      <Settings {cfg} {games} onRefresh={refresh} />
    {:else if current}
      {#key current.name}
        <GameDetail
          game={current}
          {cfg}
          {now}
          {nextRun}
          {scanning}
          busy={!!busy}
          onBackUp={() => backUp([current.name])}
          onRestore={(entry) => (restoring = { game: current, entry })}
        />
      {/key}
    {:else if backupDirs}
      <div class="empty">Aucun jeu.</div>
    {/if}
  </main>
</div>

{#if restoring}
  <RestoreDialog game={restoring.game} entry={restoring.entry} onClose={() => (restoring = null)} onDone={() => restored(restoring.game.display)} />
{/if}

{#if busy}
  <div class="busy" role="status"><span class="spin"><Icon name="loader" /></span>{busy.label}</div>
{/if}
{#if toast}
  <div class="toast" class:warn={toast.tone === "warn"} role="status"><Icon name={toast.tone === "warn" ? "warn" : "check"} />{toast.text}</div>
{/if}

<style>
  .shell { display: flex; height: 100%; }
  aside {
    width: 330px;
    flex: none;
    border-right: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .top { padding: 20px 18px 12px; display: flex; flex-direction: column; gap: 14px; }
  .brand-row { display: flex; align-items: center; justify-content: space-between; }
  .brand { font-family: var(--display); font-weight: 600; font-size: 19px; letter-spacing: -0.01em; }
  .tabs { display: flex; gap: 2px; padding: 3px; background: var(--bg-raised); border-radius: 10px; }
  .tabs button { height: 30px; padding: 0 12px; border-radius: 8px; font-size: 12.5px; color: var(--muted); font-weight: 500; }
  .tabs button:hover { color: var(--text); }
  .tabs button.active { background: var(--accent-soft); color: var(--accent); font-weight: 600; }
  .search { display: flex; align-items: center; gap: 8px; height: 40px; padding: 0 12px; border-radius: 10px; background: var(--bg-raised); color: var(--faint); border: 1px solid transparent; }
  .search:focus-within { border-color: var(--line-strong); }
  .search input { flex: 1; min-width: 0; background: none; border: 0; outline: none; color: var(--text); font: inherit; }
  .search input::placeholder { color: var(--faint); }
  kbd { font: 600 10px/1 "Inter Variable", sans-serif; color: var(--faint); border: 1px solid var(--line-strong); border-radius: 5px; padding: 3px 5px; }

  .list { flex: 1; overflow-y: auto; padding: 0 10px 12px; display: flex; flex-direction: column; gap: 2px; }
  .group { padding: 14px 10px 6px; display: flex; justify-content: space-between; color: var(--faint); }
  .group span { font-weight: 600; }
  .group.tone-changed { color: var(--changed); }
  .row { display: flex; align-items: center; gap: 12px; padding: 7px 10px; border-radius: 10px; text-align: left; width: 100%; transition: background 0.12s; }
  .row:hover { background: var(--bg-hover); }
  .row.selected { background: var(--bg-active); }
  .row.dim :global(.thumb) { opacity: 0.55; filter: saturate(0.6); }
  .row.dim .row-title { color: var(--muted); }
  .row :global(.thumb) { width: 32px; height: 48px; border-radius: 5px; flex: none; font-size: 11px; }
  .row-text { display: flex; flex-direction: column; gap: 2px; min-width: 0; flex: 1; }
  .row-title { font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .row-sub { font-size: 12px; color: var(--muted); }
  .dot { width: 8px; height: 8px; border-radius: 50%; flex: none; background: var(--faint); }
  .dot.changed { background: var(--changed); }
  .dot.new { background: var(--new); }
  .dot.ok { background: var(--accent); box-shadow: 0 0 0 3px rgba(125, 211, 192, 0.15); }
  .scan-note { display: flex; align-items: center; gap: 8px; padding: 14px 10px; color: var(--muted); font-size: 12px; }
  .scan-note .spin, .busy .spin { display: inline-flex; }

  footer { padding: 14px 18px 18px; border-top: 1px solid var(--line); display: flex; flex-direction: column; gap: 12px; }
  .status-line { display: flex; gap: 10px; align-items: flex-start; font-size: 13px; font-weight: 600; }
  .status-line .dot { margin-top: 5px; }
  .status-line > span { min-width: 0; }
  .status-line small { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; display: block; font-weight: 400; color: var(--muted); font-size: 12px; margin-top: 3px; }

  main { flex: 1; min-width: 0; overflow-y: auto; position: relative; }
  .empty { padding: 60px; color: var(--muted); }
  .error-banner { margin: 16px 24px 0; padding: 12px 16px; border-radius: 12px; background: #2a1715; color: var(--danger); display: flex; gap: 10px; align-items: center; }
  .error-banner button { margin-left: auto; }

  .busy, .toast {
    position: fixed; bottom: 22px; left: 50%; transform: translateX(-50%);
    display: flex; align-items: center; gap: 10px;
    padding: 12px 18px; border-radius: 14px;
    background: #1d262d; border: 1px solid var(--line-strong);
    box-shadow: 0 12px 40px rgba(0, 0, 0, 0.45);
    font-weight: 600; z-index: 50;
  }
  .toast { color: var(--accent); }
  .toast.warn { color: var(--changed); }
</style>
