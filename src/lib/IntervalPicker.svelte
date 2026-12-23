<script>
  import { t } from "./i18n.svelte.js";
  import { INTERVALS, MAX_INTERVAL, MIN_INTERVAL, UNITS, intervalLabel, splitInterval, unitLabel } from "./intervals.js";

  /** `extra`: choices shown before the intervals, as { value, label }. */
  let { value, extra = [], disabled = false, label, onpick } = $props();

  let open = $state(false);
  let amount = $state(2);
  let unit = $state(60);
  const choices = $derived([...extra, ...INTERVALS.map((m) => ({ value: m, label: intervalLabel(m) }))]);
  const isCustom = $derived(open || (value != null && !choices.some((c) => c.value === value)));
  const minutes = $derived(Math.round(Number(amount) * unit));
  const valid = $derived(Number(amount) > 0 && minutes >= MIN_INTERVAL && minutes <= MAX_INTERVAL);

  function openCustom() {
    const from = value || 60;
    unit = splitInterval(from)[1];
    amount = from / unit;
    open = true;
  }
  function pick(v) {
    open = false;
    if (v !== value) onpick(v);
  }
</script>

<div class="choices" role="radiogroup" aria-label={label}>
  {#each choices as c}
    <button role="radio" aria-checked={!isCustom && value === c.value} {disabled} onclick={() => pick(c.value)}>{c.label}</button>
  {/each}
  <button role="radio" aria-checked={isCustom} {disabled} onclick={openCustom}>{t("schedule.custom")}{isCustom && !open ? ` (${intervalLabel(value)})` : ""}</button>
</div>
{#if open}
  <form class="row-inline" onsubmit={(e) => { e.preventDefault(); if (valid) pick(minutes); }}>
    <!-- svelte-ignore a11y_autofocus -->
    <input class="input amount" type="number" min="1" step="any" bind:value={amount} aria-label={label} autofocus />
    <select class="input unit" bind:value={unit} aria-label={label}>
      {#each UNITS as [name, size]}<option value={size}>{unitLabel(name)}</option>{/each}
    </select>
    <button class="btn btn-ghost btn-small" type="submit" disabled={!valid || disabled}>{t("action.apply")}</button>
  </form>
  <span class="help" class:warn={!valid}>{t("schedule.limits", { min: intervalLabel(MIN_INTERVAL), max: intervalLabel(MAX_INTERVAL) })}</span>
{/if}

<style>
  .choices { display: flex; flex-wrap: wrap; gap: 8px; }
  .choices button { height: 32px; padding: 0 12px; border-radius: 16px; border: 1px solid var(--line-strong); font-size: 13px; color: var(--muted); }
  .choices button[aria-checked="true"] { background: var(--accent-soft); border-color: var(--accent); color: var(--accent); font-weight: 600; }
  .choices button:hover:not(:disabled) { border-color: var(--accent); }
  .amount { width: 90px; flex: none !important; text-align: center; }
  .unit { width: 130px; flex: none !important; }
  .warn { color: var(--changed); }
</style>
