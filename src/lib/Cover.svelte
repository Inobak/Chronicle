<script>
  import { api } from "./api.js";

  let { steamId = null, name = "", kind = "cover", class: cls = "", style = "" } = $props();

  const cache = (globalThis.__artCache ??= new Map());
  let src = $state(null);
  let failed = $state(false);

  $effect(() => {
    failed = false;
    src = null;
    if (!steamId && !name) return;
    const key = `${steamId ?? name}:${kind}:${globalThis.__artEpoch ?? 0}`;
    if (!cache.has(key)) cache.set(key, api.artwork(steamId, name, kind).catch(() => null));
    let alive = true;
    cache.get(key).then((url) => alive && (src = url));
    return () => (alive = false);
  });

  const hue = $derived([...name].reduce((h, c) => (h * 31 + c.charCodeAt(0)) % 360, 7));
  const initials = $derived(
    name
      .split(/\s+/)
      .filter((w) => /^[A-Za-z0-9]/.test(w))
      .slice(0, 2)
      .map((w) => w[0])
      .join("")
      .toUpperCase(),
  );
</script>

{#if src && !failed}
  <img {src} alt="" class={cls} {style} onerror={() => (failed = true)} draggable="false" />
{:else}
  <div
    class="fallback {cls}"
    style="{style};background:linear-gradient(160deg,hsl({hue} 35% 26%),hsl({(hue + 40) % 360} 30% 14%))"
    aria-hidden="true"
  >
    {#if kind !== "hero"}<span>{initials}</span>{/if}
  </div>
{/if}

<style>
  img { object-fit: cover; display: block; }
  .fallback {
    display: flex;
    align-items: center;
    justify-content: center;
    font-family: var(--display);
    font-weight: 600;
    color: rgba(255, 255, 255, 0.8);
    overflow: hidden;
  }
  .fallback span { font-size: 0.9em; letter-spacing: 0.02em; }
</style>
