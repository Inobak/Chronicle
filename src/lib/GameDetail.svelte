<script>
  import { api, formatBytes, fullDate, relative, shortPath } from "./api.js";
  import { t } from "./i18n.svelte.js";
  import Cover from "./Cover.svelte";
  import Icon from "./Icon.svelte";
  import IntervalPicker from "./IntervalPicker.svelte";
  import { intervalLabel } from "./intervals.js";

  let { game, cfg, now, scanning, busy, onBackUp, onSchedule, onOpenSchedule, notify, onRestore, onCustomize } = $props();

  let showAll = $state(false);

  const customEntry = $derived((cfg?.config?.customGames ?? []).find((c) => c.name === game.name));
  const retention = $derived(customEntry?.retention?.full ?? cfg?.config?.backup?.retention?.full ?? 0);
  const backupDirCount = $derived(game.history.filter((h) => h.role === "backup").length);
  const canBackUp = $derived(game.status.key === "changed" || game.status.key === "new");
  const willPrune = $derived(canBackUp && retention > 0 && backupDirCount >= retention);
  const autoEnabled = $derived(cfg?.timer?.enabled && game.status.key !== "off" && game.status.key !== "absent");
  const timer = $derived(cfg?.timer ?? {});
  const own = $derived(timer.games?.[game.name] ?? null);
  const next = $derived(own ? own.next : timer.next);
  const nextRun = $derived(next ? new Date(next * 1000) : null);
  let scheduleBusy = $state(false);

  /** "" follows the general setting, 0 is never. */
  async function setInterval(value) {
    scheduleBusy = true;
    try {
      onSchedule(await api.setGameSchedule(game.name, value === "" ? null : value));
      notify(t("toast.saved"));
    } catch (e) {
      notify(String(e), "warn");
    } finally {
      scheduleBusy = false;
    }
  }
  const roles = $derived(new Set(game.history.map((h) => h.role)));
  const store = $derived(game.custom ? t("detail.customGame") : game.steamId ? "Steam" : t("detail.manifest"));
  const metaLine = $derived(
    [store, game.bytes ? formatBytes(game.bytes) : null, game.history.length ? t("detail.backups", { n: game.history.length }) : t("detail.noBackups")]
      .filter(Boolean)
      .join(" · "),
  );
  const listed = $derived(showAll ? game.files.filter((f) => !f.ignored) : game.changes);

  function relPath(p) {
    const root = game.locations.find((l) => p.startsWith(l + "/"));
    return root && game.locations.length === 1 ? p.slice(root.length + 1) : shortPath(p);
  }
  function capitalize(s) {
    return s.charAt(0).toLocaleUpperCase() + s.slice(1);
  }
  const sym = { New: "+", Different: "~", Removed: "−", Same: "·", Unknown: "?" };
</script>

<section class="hero">
  <div class="art">
    <Cover steamId={game.steamId} name={game.display} kind="hero" class="hero-img" />
  </div>
  <div class="hero-body">
    <div class="chips">
      {#if game.status.key === "changed"}
        <span class="chip changed">{t("detail.changedFiles", { n: game.changes.length })} · {formatBytes(game.changedBytes)}</span>
      {:else if game.status.key === "new"}
        <span class="chip new">{t("detail.newNever")}</span>
      {:else if game.status.key === "ok"}
        <span class="chip ok"><Icon name="check" size={13} stroke={2.6} />{t("status.ok")}</span>
      {:else if game.status.key === "absent"}
        <span class="chip muted">{t("detail.absent")}</span>
      {:else if game.status.key === "off"}
        <span class="chip muted">{t("status.off")}</span>
      {:else}
        <span class="chip muted"><span class="spin" style="display:inline-flex"><Icon name="loader" size={12} /></span>{t("status.scanning")}</span>
      {/if}
      {#if game.custom}<span class="chip muted">{t("detail.customized")}</span>{/if}
      {#if customEntry?.retention}<span class="chip muted">{t("detail.ownRetention", { n: customEntry.retention.full })}</span>{/if}
    </div>
    <h1>{game.display}</h1>
    <div class="actions">
      {#if canBackUp}
        <button class="btn btn-primary" disabled={busy} onclick={onBackUp}>
          <Icon name="save" size={16} stroke={2.4} />{t("action.backUpNow")}
        </button>
      {/if}
      {#if game.history[0]}
        <button class="btn {game.status.key === 'absent' ? 'btn-primary' : 'btn-glass'}" disabled={busy} onclick={() => onRestore(game.history[0])}>
          <Icon name="restore" size={16} />{t("action.restoreLatest")}
        </button>
      {/if}
      {#if game.saveRoot}
        <button class="btn btn-glass" onclick={() => api.openPath(game.saveRoot)} title={game.saveRoot}>
          <Icon name="folder" size={16} />{t("action.openFolder")}
        </button>
      {/if}
      <button class="btn btn-glass icon-only" onclick={onCustomize} title={t("action.customize")} aria-label={t("action.customize")}>
        <Icon name="sliders" size={16} />
      </button>
      <span class="meta">{metaLine}</span>
    </div>
    {#if willPrune}
      <p class="hint">{t("detail.prune", { n: retention })}</p>
    {/if}
  </div>
</section>

<div class="cols">
  <section class="history" aria-labelledby="h-hist">
    <h2 id="h-hist" class="eyebrow">{t("detail.history")}</h2>
    <ol>
      {#if autoEnabled && nextRun}
        <li class="item upcoming">
          <span class="rail"><span class="node"></span></span>
          <div class="card">
            <span class="when">{capitalize(relative(nextRun, now))}</span>
            <span class="detail">{canBackUp ? t("detail.autoIncluded") : t("detail.autoIfChanged")}</span>
          </div>
        </li>
      {/if}
      {#each game.history as h, i (h.dir + h.name)}
        <li class="item" class:latest={i === 0}>
          <span class="rail"><span class="node"></span></span>
          <div class="card">
            <span class="text">
              <span class="when">{fullDate(h.date)}</span>
              <span class="detail">
                {[
                  now - h.date < 7 * 86400000 ? relative(h.date, now) : null,
                  i === 0 ? t("detail.current") : null,
                  h.name !== "." && !/^backup-\d/.test(h.name) ? h.name : null,
                  roles.size > 1 ? (h.role === "backup" ? t("detail.fromBackupDir") : t("detail.fromRestoreDir")) : null,
                  h.comment ? `« ${h.comment} »` : null,
                ].filter(Boolean).join(" · ")}
              </span>
            </span>
            {#if h.locked}<span class="lock" title={t("detail.locked")}><Icon name="lock" size={14} /></span>{/if}
            <button class="btn btn-ghost btn-small restore" disabled={busy} onclick={() => onRestore(h)}>{t("action.restore")}</button>
          </div>
        </li>
      {:else}
        <li class="none">{t("detail.noBackupsYet")}</li>
      {/each}
    </ol>
  </section>

  <section class="files" aria-labelledby="h-files">
    <div class="files-head">
      <h2 id="h-files" class="eyebrow">{showAll ? t("detail.files") : t("detail.changes")}</h2>
      {#if game.files.length}
        <button class="link" onclick={() => (showAll = !showAll)}>{showAll ? t("detail.changesOnly") : t("detail.allFiles", { n: game.files.filter((f) => !f.ignored).length })}</button>
      {/if}
    </div>
    <div class="panel">
      {#if scanning && !game.files.length}
        <div class="skeleton" style="height:12px;width:80%"></div>
        <div class="skeleton" style="height:12px;width:60%"></div>
      {:else if listed.length}
        <ul>
          {#each listed.slice(0, 200) as f (f.path)}
            <li title={f.path}>
              <span class="sym {f.change}">{sym[f.change] ?? "·"}</span>
              <span class="path">{relPath(f.path)}</span>
              <span class="size">{formatBytes(f.bytes)}</span>
            </li>
          {/each}
        </ul>
        {#if listed.length > 200}<p class="more">{t("detail.andMore", { n: listed.length - 200 })}</p>{/if}
      {:else}
        <p class="quiet">{game.files.length ? t("detail.nothingChanged") : game.status.key === "absent" ? t("detail.notOnPc") : t("detail.noFiles")}</p>
      {/if}
      {#if game.locations.length}
        <div class="sep"></div>
        {#each game.locations as loc}
          <button class="root" onclick={() => api.openPath(loc)} title={t("action.open")}>{shortPath(loc)}</button>
        {/each}
      {/if}
      <button class="link add-path" onclick={onCustomize}><Icon name="plus" size={13} />{t("detail.addPath")}</button>
    </div>
    {#if timer.supported && game.status.key !== "off"}
      <div class="auto">
        <h2 class="eyebrow">{t("settings.schedule")}</h2>
        <div class="panel">
          {#if timer.enabled}
            <IntervalPicker
              value={own ? own.minutes : ""}
              extra={[{ value: "", label: t("schedule.follow", { interval: intervalLabel(timer.minutes ?? 60) }) }, { value: 0, label: t("schedule.never") }]}
              label={t("settings.schedule")}
              disabled={scheduleBusy}
              onpick={setInterval}
            />
          {:else}
            <button class="link" style="text-align:left" onclick={onOpenSchedule}>{t("footer.inactive")}</button>
          {/if}
        </div>
      </div>
    {/if}
  </section>
</div>

<style>
  .hero { position: relative; min-height: 320px; display: flex; flex-direction: column; justify-content: flex-end; overflow: hidden; }
  .art { position: absolute; inset: 0; }
  .art :global(.hero-img) { width: 100%; height: 100%; object-position: center 30%; }
  .art::after { content: ""; position: absolute; inset: 0; background: linear-gradient(180deg, color-mix(in srgb, var(--bg) 10%, transparent) 0%, color-mix(in srgb, var(--bg) 55%, transparent) 50%, var(--bg) 100%), linear-gradient(90deg, color-mix(in srgb, var(--bg) 55%, transparent) 0%, transparent 60%); }
  .hero-body { position: relative; padding: 32px 40px 28px; display: flex; flex-direction: column; gap: 14px; }
  .chips { display: flex; gap: 8px; flex-wrap: wrap; }
  .chip { display: inline-flex; align-items: center; gap: 6px; padding: 5px 10px; border-radius: 8px; font-size: 12px; font-weight: 700; }
  .chip.changed { background: var(--changed); color: var(--changed-ink); }
  .chip.new { background: var(--new); color: var(--new-ink); }
  .chip.ok { background: color-mix(in srgb, var(--bg) 60%, transparent); color: var(--accent); backdrop-filter: blur(6px); }
  .chip.muted { background: color-mix(in srgb, var(--bg) 60%, transparent); color: var(--text-2); backdrop-filter: blur(6px); }
  h1 { margin: 0; font-family: var(--display); font-weight: 600; font-size: 46px; letter-spacing: -0.02em; line-height: 1.05; text-shadow: 0 2px 24px color-mix(in srgb, var(--bg) 60%, transparent); }
  .actions { display: flex; flex-wrap: wrap; align-items: center; gap: 10px; }
  .meta { font-size: 13px; color: var(--text-2); margin-left: 6px; }
  .hint { margin: 0; font-size: 12px; color: var(--muted); }

  .cols { display: flex; flex-wrap: wrap; gap: 32px; padding: 12px 40px 40px; }
  .history { flex: 3 1 400px; min-width: 0; }
  .files { flex: 2 1 280px; min-width: 0; }
  h2 { margin: 0 0 12px; }
  ol { list-style: none; margin: 0; padding: 0; }
  .item { display: flex; gap: 16px; }
  .rail { width: 14px; display: flex; flex-direction: column; align-items: center; position: relative; }
  .rail::after { content: ""; position: absolute; top: 0; bottom: 0; width: 2px; background: var(--line); }
  .item:first-child .rail::after { top: 24px; }
  .item:last-child .rail::after { bottom: calc(100% - 24px); }
  .node { position: relative; z-index: 1; width: 12px; height: 12px; border-radius: 50%; margin-top: 18px; background: var(--line-strong); box-shadow: 0 0 0 4px var(--bg); }
  .upcoming .node { background: transparent; border: 2px dashed var(--changed); }
  .latest .node { background: var(--accent); }
  .card { flex: 1; display: flex; align-items: center; gap: 12px; padding: 12px 14px; border-radius: 12px; margin-bottom: 4px; transition: background .12s; }
  .item:not(.upcoming) .card:hover { background: var(--raised); }
  .latest .card { background: var(--raised); }
  .text { display: flex; flex-direction: column; gap: 3px; flex: 1; min-width: 0; }
  .when { font-size: 15px; font-weight: 600; }
  .upcoming .card { flex-direction: column; align-items: flex-start; gap: 3px; }
  .upcoming .when { color: var(--changed); }
  .detail { font-size: 12px; color: var(--muted); }
  .lock { color: var(--muted); display: inline-flex; }
  .restore { color: var(--accent); opacity: .85; }
  .card:hover .restore, .latest .restore { opacity: 1; }
  .none { color: var(--muted); padding: 12px 0; }

  .auto { margin-top: 28px; }
  .files-head { display: flex; justify-content: space-between; align-items: baseline; }
  .link { color: var(--accent); font-size: 12px; font-weight: 600; }
  .link:hover { text-decoration: underline; }
  .panel { padding: 16px; border-radius: 14px; background: var(--raised); display: flex; flex-direction: column; gap: 10px; font-size: 13px; }
  ul { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 9px; max-height: 360px; overflow-y: auto; }
  li { display: flex; gap: 10px; align-items: baseline; }
  .sym { width: 14px; font-weight: 700; color: var(--faint); flex: none; }
  .sym.New { color: var(--new); }
  .sym.Different { color: var(--changed); }
  .sym.Removed { color: var(--danger); }
  .path { flex: 1; min-width: 0; color: var(--text-2); word-break: break-all; user-select: text; }
  .size { color: var(--muted); flex: none; font-variant-numeric: tabular-nums; }
  .quiet, .more { margin: 0; color: var(--muted); }
  .sep { height: 1px; background: var(--line); }
  .root { text-align: left; color: var(--faint); line-height: 1.5; word-break: break-all; font-size: 12px; }
  .root:hover { color: var(--accent); }
  .icon-only { padding: 0; width: 40px; justify-content: center; }
  .add-path { display: inline-flex; align-items: center; gap: 6px; align-self: flex-start; }
</style>
