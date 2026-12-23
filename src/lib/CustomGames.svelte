<script>
  import { t } from "./i18n.svelte.js";
  import Icon from "./Icon.svelte";
  import Toggle from "./Toggle.svelte";
  import ListEditor from "./ListEditor.svelte";

  let { config = $bindable(), games, focus = $bindable(null) } = $props();

  let selectedIndex = $state(config.customGames.length ? 0 : -1);
  let filter = $state("");

  const blank = (name = "") => ({ name, integration: "extend", files: [], registry: [], installDir: [], winePrefix: [] });
  const entry = $derived(config.customGames[selectedIndex] ?? null);
  const visible = $derived(
    config.customGames
      .map((g, i) => ({ g, i }))
      .filter(({ g }) => !filter.trim() || g.name.toLowerCase().includes(filter.trim().toLowerCase())),
  );

  $effect(() => {
    if (!focus) return;
    let i = config.customGames.findIndex((g) => g.name === focus);
    if (i < 0) {
      config.customGames.push(blank(focus));
      i = config.customGames.length - 1;
    }
    selectedIndex = i;
    focus = null;
  });

  function add() {
    config.customGames.push(blank());
    selectedIndex = config.customGames.length - 1;
    setTimeout(() => document.getElementById("cg-name")?.focus());
  }
  function remove() {
    config.customGames.splice(selectedIndex, 1);
    selectedIndex = Math.min(selectedIndex, config.customGames.length - 1);
  }
  function setKind(kind) {
    if (kind === "alias") entry.alias ??= "";
    else {
      delete entry.alias;
      delete entry.preferAlias;
    }
  }
  function setRetention(on) {
    if (on) entry.retention = { ...config.backup.retention };
    else delete entry.retention;
  }
  function clamp(r) {
    r.full = Math.max(1, Math.min(255, Math.round(Number(r.full) || 1)));
    r.differential = Math.max(0, Math.min(255, Math.round(Number(r.differential) || 0)));
  }
</script>

<datalist id="known-games">
  {#each games as g}<option value={g.name}></option>{/each}
</datalist>

<div class="wrap">
  <section class="list" aria-label={t("custom.title")}>
    <header>
      <h1>{t("custom.title")}</h1>
      <p>{t("custom.intro")}</p>
    </header>
    <label class="filter"><Icon name="search" size={14} /><input bind:value={filter} placeholder={t("custom.filter")} aria-label={t("custom.filter")} /></label>
    <div class="items">
      {#each visible as { g, i } (i)}
        <button class="item" class:active={i === selectedIndex} class:off={g.ignore} onclick={() => (selectedIndex = i)}>
          <span class="name">{g.name || t("custom.untitled")}</span>
          <span class="tags">
            {#if g.alias != null}<span class="tag">{t("custom.alias")}</span>{:else}<span class="tag">{g.integration === "override" ? t("custom.override") : t("custom.extend")}</span>{/if}
            {#if g.retention}<span class="tag">{t("custom.retentionTag", { n: g.retention.full })}</span>{/if}
            {#if g.ignore}<span class="tag">{t("status.off")}</span>{/if}
          </span>
        </button>
      {:else}
        <p class="empty">{t("custom.none")}</p>
      {/each}
    </div>
    <button class="btn btn-primary btn-small" onclick={add}><Icon name="plus" size={14} stroke={2.4} />{t("custom.add")}</button>
  </section>

  <section class="editor">
    {#if entry}
      <div class="head">
        <input id="cg-name" class="input title" bind:value={entry.name} list="known-games" placeholder={t("custom.namePlaceholder")} aria-label={t("custom.name")} />
        <button class="icon-btn danger" onclick={remove} title={t("custom.delete")} aria-label={t("custom.delete")}><Icon name="trash" size={17} /></button>
      </div>
      <span class="help">{t("custom.nameHelp")}</span>

      <div class="card">
        <Toggle checked={!entry.ignore} title={t("custom.enabled")} help={t("custom.enabledHelp")} onchange={(on) => (on ? delete entry.ignore : (entry.ignore = true))} />
        <div class="field">
          <span class="label">{t("custom.kind")}</span>
          <div class="segmented" role="radiogroup" aria-label={t("custom.kind")}>
            <button role="radio" aria-checked={entry.alias == null} onclick={() => setKind("game")}>{t("custom.kindGame")}</button>
            <button role="radio" aria-checked={entry.alias != null} onclick={() => setKind("alias")}>{t("custom.alias")}</button>
          </div>
        </div>
        {#if entry.alias != null}
          <div class="field">
            <span class="label">{t("custom.aliasOf")}</span>
            <input class="input" bind:value={entry.alias} list="known-games" aria-label={t("custom.aliasOf")} />
            <span class="help">{t("custom.aliasHelp")}</span>
          </div>
          <Toggle checked={!!entry.preferAlias} title={t("custom.preferAlias")} onchange={(on) => (on ? (entry.preferAlias = true) : delete entry.preferAlias)} />
        {:else}
          <div class="field">
            <span class="label">{t("custom.integration")}</span>
            <div class="segmented" role="radiogroup" aria-label={t("custom.integration")}>
              <button role="radio" aria-checked={entry.integration === "extend"} onclick={() => (entry.integration = "extend")}>{t("custom.extend")}</button>
              <button role="radio" aria-checked={entry.integration === "override"} onclick={() => (entry.integration = "override")}>{t("custom.override")}</button>
            </div>
            <span class="help">{entry.integration === "extend" ? t("custom.extendHelp") : t("custom.overrideHelp")}</span>
          </div>
        {/if}
      </div>

      {#if entry.alias == null}
        <div class="card">
          <h3>{t("custom.paths")}</h3>
          <span class="help">{@html t("custom.pathsHelp")}</span>
          <ListEditor bind:items={entry.files} placeholder="<home>/.local/share/…" addLabel={t("custom.addPath")} />
        </div>
        <div class="card">
          <h3>{t("custom.winePrefix")}</h3>
          <span class="help">{t("custom.winePrefixHelp")}</span>
          <ListEditor bind:items={entry.winePrefix} placeholder="~/.local/share/Steam/steamapps/compatdata/…/pfx" addLabel={t("custom.addPrefix")} />
        </div>
        <div class="card two">
          <div>
            <h3>{t("custom.registry")}</h3>
            <span class="help">{t("custom.registryHelp")}</span>
            <ListEditor bind:items={entry.registry} paths={false} placeholder="HKEY_CURRENT_USER/Software/…" />
          </div>
          <div>
            <h3>{t("custom.installDir")}</h3>
            <span class="help">{t("custom.installDirHelp")}</span>
            <ListEditor bind:items={entry.installDir} paths={false} placeholder={t("custom.installDirPlaceholder")} />
          </div>
        </div>
      {/if}

      <div class="card">
        <Toggle checked={!!entry.retention} title={t("custom.ownRetention")} help={t("custom.ownRetentionHelp")} onchange={setRetention} />
        {#if entry.retention}
          <div class="row-inline retention">
            <label>{t("retention.full")}<input class="input" type="number" min="1" max="255" bind:value={entry.retention.full} onchange={() => clamp(entry.retention)} /></label>
            <label>{t("retention.differential")}<input class="input" type="number" min="0" max="255" bind:value={entry.retention.differential} onchange={() => clamp(entry.retention)} /></label>
          </div>
        {/if}
      </div>
    {:else}
      <div class="placeholder">
        <Icon name="games" size={36} stroke={1.5} />
        <p>{t("custom.pick")}</p>
        <button class="btn btn-primary btn-small" onclick={add}><Icon name="plus" size={14} />{t("custom.add")}</button>
      </div>
    {/if}
  </section>
</div>

<style>
  .wrap { display: flex; min-height: 100%; }
  .list { width: 300px; flex: none; padding: 28px 16px; border-right: 1px solid var(--line); display: flex; flex-direction: column; gap: 12px; position: sticky; top: 0; align-self: flex-start; max-height: 100vh; }
  header h1 { margin: 0; font-family: var(--display); font-size: 26px; font-weight: 600; letter-spacing: -0.02em; }
  header p { margin: 6px 0 0; font-size: 13px; color: var(--muted); line-height: 1.45; }
  .filter { display: flex; align-items: center; gap: 8px; height: 36px; padding: 0 10px; border-radius: 9px; background: var(--raised); color: var(--faint); }
  .filter input { flex: 1; min-width: 0; background: none; border: 0; outline: none; color: var(--text); font: inherit; }
  .items { flex: 1; overflow-y: auto; display: flex; flex-direction: column; gap: 2px; }
  .item { display: flex; flex-direction: column; gap: 4px; padding: 10px 12px; border-radius: 10px; text-align: left; }
  .item:hover { background: var(--hover); }
  .item.active { background: var(--active); }
  .item.off .name { color: var(--muted); text-decoration: line-through; }
  .name { font-weight: 600; }
  .tags { display: flex; gap: 6px; flex-wrap: wrap; }
  .tag { font-size: 11px; padding: 2px 7px; border-radius: 6px; background: var(--hover); color: var(--muted); }
  .empty { color: var(--muted); font-size: 13px; padding: 8px 12px; }
  .editor { flex: 1; min-width: 0; padding: 28px 40px 100px; max-width: 820px; display: flex; flex-direction: column; gap: 14px; }
  .head { display: flex; gap: 10px; align-items: center; }
  .title { flex: 1; height: 48px; font-family: var(--display); font-size: 22px; font-weight: 600; }
  .help { font-size: 12px; color: var(--muted); line-height: 1.45; }
  .help :global(code) { font-size: 11.5px; background: var(--bg); padding: 1px 5px; border-radius: 4px; }
  .card { padding: 18px 20px; border-radius: 16px; background: var(--raised); display: flex; flex-direction: column; gap: 10px; }
  .card.two { display: grid; grid-template-columns: repeat(auto-fit, minmax(260px, 1fr)); gap: 20px; }
  .card.two > div { display: flex; flex-direction: column; gap: 10px; }
  .card h3 { margin: 0; font-size: 15px; font-weight: 600; }
  .segmented { display: inline-flex; padding: 3px; border-radius: 10px; background: var(--bg); border: 1px solid var(--line-strong); align-self: flex-start; }
  .segmented button { height: 32px; padding: 0 14px; border-radius: 7px; font-size: 13px; color: var(--muted); }
  .segmented button[aria-checked="true"] { background: var(--accent-soft); color: var(--accent); font-weight: 600; }
  .retention label { display: flex; align-items: center; gap: 8px; font-size: 13px; color: var(--muted); }
  .retention .input { width: 80px; text-align: center; }
  .placeholder { margin: auto; display: flex; flex-direction: column; align-items: center; gap: 12px; color: var(--muted); padding-top: 120px; }
</style>
