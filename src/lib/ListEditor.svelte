<script>
  import { t } from "./i18n.svelte.js";
  import Icon from "./Icon.svelte";
  import PathField from "./PathField.svelte";

  let { items = $bindable([]), placeholder = "", paths = true, file = false, addLabel } = $props();
</script>

<div class="list">
  {#each items as _, i (i)}
    {#if paths}
      <PathField bind:value={items[i]} {placeholder} {file} onremove={() => items.splice(i, 1)} />
    {:else}
      <div class="row-inline">
        <input class="input" bind:value={items[i]} {placeholder} aria-label={placeholder} spellcheck="false" />
        <button class="icon-btn danger" onclick={() => items.splice(i, 1)} title={t("action.remove")} aria-label={t("action.remove")}><Icon name="trash" size={16} /></button>
      </div>
    {/if}
  {/each}
  <button class="add" onclick={() => items.push("")}><Icon name="plus" size={14} />{addLabel ?? t("action.add")}</button>
</div>

<style>
  .list { display: flex; flex-direction: column; gap: 8px; }
  .add { align-self: flex-start; display: inline-flex; align-items: center; gap: 6px; height: 32px; padding: 0 10px; border-radius: 8px; color: var(--accent); font-size: 13px; font-weight: 600; }
  .add:hover { background: var(--accent-soft); }
</style>
