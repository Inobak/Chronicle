<script>
  import { onMount } from "svelte";
  import { api, formatBytes, fullDate, relative, shortPath } from "./api.js";
  import Icon from "./Icon.svelte";
  import { t } from "./i18n.svelte.js";

  let { game, entry, onClose, onDone } = $props();

  let preview = $state(null);
  let error = $state(null);
  let running = $state(false);
  let dialog;

  const files = $derived(
    Object.entries(preview?.games?.[game.name]?.files ?? {})
      .map(([path, f]) => ({ path, ...f }))
      .filter((f) => !f.ignored),
  );
  const overwrite = $derived(files.filter((f) => f.change === "Different" || f.change === "New"));
  const same = $derived(files.length - overwrite.length);

  onMount(async () => {
    dialog.showModal();
    try {
      preview = await api.restore(game.name, entry.dir, entry.name === "." ? null : entry.name, true);
    } catch (e) {
      error = String(e);
    }
  });

  async function confirm() {
    running = true;
    try {
      const out = await api.restore(game.name, entry.dir, entry.name === "." ? null : entry.name, false);
      if (out?.errors?.someGamesFailed) throw new Error(t("restore.someFailed"));
      onDone();
    } catch (e) {
      error = String(e);
      running = false;
    }
  }
  const sym = { New: "+", Different: "~", Removed: "−", Same: "·" };
</script>

<dialog bind:this={dialog} onclose={onClose} aria-labelledby="r-title">
  <header>
    <div>
      <h2 id="r-title">{t("restore.title", { name: game.display })}</h2>
      <p>{t("restore.from", { date: fullDate(entry.date) })} · {relative(entry.date)}</p>
    </div>
    <button class="x" aria-label={t("action.close")} onclick={() => dialog.close()}><Icon name="close" /></button>
  </header>

  <div class="body">
    {#if error}
      <p class="err"><Icon name="warn" /> {error}</p>
    {:else if !preview}
      <p class="muted"><span class="spin" style="display:inline-flex"><Icon name="loader" size={14} /></span> {t("restore.comparing")}</p>
    {:else if !overwrite.length}
      <p class="ok"><Icon name="check" /> {t("restore.identical")}</p>
    {:else}
      <p class="lead">
        {t("restore.willReplace", { n: overwrite.length })}{#if same} {t("restore.alreadySame", { n: same })}{/if}
      </p>
      <ul>
        {#each overwrite.slice(0, 80) as f (f.path)}
          <li title={f.path}><span class="sym {f.change}">{sym[f.change]}</span><span class="path">{shortPath(f.original_path ?? f.originalPath ?? f.path)}</span><span class="size">{formatBytes(f.bytes)}</span></li>
        {/each}
      </ul>
      {#if game.status.key === "changed"}
        <p class="warn"><Icon name="warn" size={14} /> {t("restore.unsavedWarn")}</p>
      {/if}
    {/if}
  </div>

  <footer>
    <span class="src">{shortPath(entry.dir)}</span>
    <button class="btn btn-ghost" onclick={() => dialog.close()}>{t("action.cancel")}</button>
    <button class="btn btn-primary" disabled={!preview || !overwrite.length || running} onclick={confirm}>
      {#if running}<span class="spin" style="display:inline-flex"><Icon name="loader" /></span>{:else}<Icon name="restore" />{/if}
      {t("action.restore")}
    </button>
  </footer>
</dialog>

<style>
  dialog { width: min(640px, calc(100vw - 48px)); padding: 0; border: 1px solid var(--line-strong); border-radius: 18px; background: var(--overlay); color: var(--text); box-shadow: 0 30px 80px var(--shadow); }
  dialog::backdrop { background: color-mix(in srgb, var(--bg) 60%, transparent); backdrop-filter: blur(4px); }
  header { display: flex; gap: 16px; align-items: flex-start; padding: 22px 24px 8px; }
  h2 { margin: 0; font-family: var(--display); font-size: 22px; font-weight: 600; }
  header p { margin: 4px 0 0; color: var(--muted); font-size: 13px; }
  .x { margin-left: auto; color: var(--muted); padding: 6px; border-radius: 8px; display: inline-flex; }
  .x:hover { background: var(--hover); color: var(--text); }
  .body { padding: 8px 24px 16px; display: flex; flex-direction: column; gap: 12px; }
  .lead { margin: 0; }
  ul { list-style: none; margin: 0; padding: 12px 14px; border-radius: 12px; background: var(--raised); max-height: 260px; overflow-y: auto; display: flex; flex-direction: column; gap: 8px; font-size: 13px; }
  li { display: flex; gap: 10px; }
  .sym { width: 14px; font-weight: 700; }
  .sym.Different { color: var(--changed); }
  .sym.New { color: var(--new); }
  .path { flex: 1; word-break: break-all; color: var(--text-2); }
  .size { color: var(--muted); }
  p { display: flex; gap: 8px; align-items: center; }
  .muted { color: var(--muted); margin: 0; }
  .ok { color: var(--accent); margin: 0; }
  .err { color: var(--danger); margin: 0; }
  .warn { color: var(--changed); margin: 0; font-size: 13px; align-items: flex-start; }
  footer { display: flex; align-items: center; gap: 10px; padding: 14px 24px 20px; border-top: 1px solid var(--line); }
  .src { margin-right: auto; color: var(--faint); font-size: 12px; }
</style>
