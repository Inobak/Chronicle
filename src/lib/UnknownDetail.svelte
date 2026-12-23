<script>
  import { api, formatBytes, relative, shortPath } from "./api.js";
  import { t } from "./i18n.svelte.js";
  import Cover from "./Cover.svelte";
  import Icon from "./Icon.svelte";

  let { item, now, busy, onAdd, onIgnore } = $props();

  let name = $state(item.name);
  let picked = $state(Object.fromEntries(item.paths.map((p) => [p.path, true])));

  const chosen = $derived(item.paths.filter((p) => picked[p.path]).map((p) => p.path));
  const source = $derived(item.nameSource ? t(`provider.${item.nameSource}`) : t("unknown.fromFolder"));

  /** Chemin relatif au préfixe : …/drive_c/users/steamuser/AppData/LocalLow/Éditeur/Jeu → AppData/LocalLow/Éditeur/Jeu */
  function inPrefix(p) {
    const m = p.match(/\/drive_c\/users\/[^/]+\/(.*)$/);
    return m ? m[1] : shortPath(p);
  }
</script>

<section class="hero">
  <div class="art">
    <Cover steamId={item.steamId} name={item.name} kind="hero" class="hero-img" />
  </div>
  <div class="hero-body">
    <div class="chips">
      <span class="chip warn"><Icon name="sparkle" size={13} />{t("unknown.chip")}</span>
      <span class="chip muted">{t("unknown.nameFrom", { source })}</span>
    </div>
    <input class="title" bind:value={name} aria-label={t("custom.name")} spellcheck="false" />
    <div class="actions">
      <button class="btn btn-primary" disabled={busy || !name.trim() || !chosen.length} onclick={() => onAdd(name.trim(), chosen)}>
        <Icon name="plus" size={16} stroke={2.4} />{t("unknown.add")}
      </button>
      <button class="btn btn-glass" onclick={() => api.openPath(item.paths[0].path)}>
        <Icon name="folder" size={16} />{t("action.openFolder")}
      </button>
      <button class="btn btn-glass" disabled={busy} onclick={onIgnore}>{t("unknown.ignore")}</button>
      <span class="meta">{[formatBytes(item.bytes), t("row.files", { n: item.files }), item.modified ? t("unknown.modified", { when: relative(new Date(item.modified), now) }) : null].filter(Boolean).join(" · ")}</span>
    </div>
  </div>
</section>

<div class="body">
  <p class="explain">{t("unknown.explain")}</p>

  <h2 class="eyebrow">{t("unknown.folders")}</h2>
  <ul class="paths">
    {#each item.paths as p (p.path)}
      <li>
        <label>
          <input type="checkbox" bind:checked={picked[p.path]} />
          <span class="p">
            <span class="rel">{inPrefix(p.path)}</span>
            <span class="sub">{formatBytes(p.bytes)} · {t("row.files", { n: p.files })}</span>
          </span>
        </label>
        <button class="icon-btn" onclick={() => api.openPath(p.path)} title={t("action.open")} aria-label={t("action.open")}><Icon name="folder" size={15} /></button>
      </li>
    {/each}
  </ul>
  {#if item.prefix}
    <p class="prefix">{t("unknown.prefix")} <code>{shortPath(item.prefix)}</code>{#if item.steamId} · Steam {item.steamId}{/if}</p>
  {/if}
</div>

<style>
  .hero { position: relative; min-height: 300px; display: flex; flex-direction: column; justify-content: flex-end; overflow: hidden; }
  .art { position: absolute; inset: 0; }
  .art :global(.hero-img) { width: 100%; height: 100%; object-position: center 30%; }
  .art::after { content: ""; position: absolute; inset: 0; background: linear-gradient(180deg, color-mix(in srgb, var(--bg) 10%, transparent) 0%, color-mix(in srgb, var(--bg) 55%, transparent) 50%, var(--bg) 100%), linear-gradient(90deg, color-mix(in srgb, var(--bg) 55%, transparent) 0%, transparent 60%); }
  .hero-body { position: relative; padding: 32px 40px 24px; display: flex; flex-direction: column; gap: 14px; }
  .chips { display: flex; gap: 8px; flex-wrap: wrap; }
  .chip { display: inline-flex; align-items: center; gap: 6px; padding: 5px 10px; border-radius: 8px; font-size: 12px; font-weight: 700; }
  .chip.warn { background: var(--changed); color: var(--changed-ink); }
  .chip.muted { background: color-mix(in srgb, var(--bg) 60%, transparent); color: var(--text-2); backdrop-filter: blur(6px); }
  .title { font-family: var(--display); font-weight: 600; font-size: 40px; letter-spacing: -0.02em; line-height: 1.1; color: var(--text); background: transparent; border: 1px solid transparent; border-radius: 10px; padding: 2px 8px; margin-left: -9px; outline: none; width: 100%; }
  .title:hover { border-color: var(--line-strong); }
  .title:focus { border-color: var(--accent); background: color-mix(in srgb, var(--bg) 70%, transparent); }
  .actions { display: flex; flex-wrap: wrap; align-items: center; gap: 10px; }
  .meta { font-size: 13px; color: var(--text-2); margin-left: 6px; }
  .body { padding: 8px 40px 40px; max-width: 900px; }
  .explain { margin: 0 0 24px; color: var(--muted); line-height: 1.55; font-size: 13.5px; }
  h2 { margin: 0 0 10px; }
  .paths { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 6px; }
  .paths li { display: flex; align-items: center; gap: 10px; padding: 10px 12px; border-radius: 12px; background: var(--raised); }
  .paths label { flex: 1; display: flex; align-items: center; gap: 12px; min-width: 0; cursor: pointer; }
  .paths input { accent-color: var(--accent); width: 17px; height: 17px; flex: none; }
  .p { display: flex; flex-direction: column; gap: 2px; min-width: 0; }
  .rel { font-size: 13px; overflow-wrap: anywhere; }
  .sub { font-size: 12px; color: var(--muted); }
  .prefix { margin: 16px 0 0; font-size: 12px; color: var(--muted); }
  .prefix code { font-size: 11.5px; background: var(--raised); padding: 2px 6px; border-radius: 5px; }
</style>
