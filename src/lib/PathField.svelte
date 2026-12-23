<script>
  import { open } from "@tauri-apps/plugin-dialog";
  import { t } from "./i18n.svelte.js";
  import Icon from "./Icon.svelte";

  let { value = $bindable(""), placeholder = "", file = false, label = "", onremove = null } = $props();

  async function browse() {
    const picked = await open({ directory: !file, multiple: false, defaultPath: value || undefined });
    if (typeof picked === "string") value = picked;
  }
</script>

<div class="row-inline">
  <input class="input" bind:value {placeholder} aria-label={label || placeholder} spellcheck="false" />
  <button class="icon-btn" onclick={browse} title={t("action.browse")} aria-label={t("action.browse")}><Icon name="folder" size={16} /></button>
  {#if onremove}
    <button class="icon-btn danger" onclick={onremove} title={t("action.remove")} aria-label={t("action.remove")}><Icon name="trash" size={16} /></button>
  {/if}
</div>
