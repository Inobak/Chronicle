<script>
  let { checked = $bindable(false), title, help = "", disabled = false, onchange = null } = $props();

  function toggle() {
    if (onchange) onchange(!checked);
    else checked = !checked;
  }
</script>

<button class="toggle-row" role="switch" aria-checked={checked} {disabled} onclick={toggle}>
  <span class="txt"><b>{title}</b>{#if help}<span>{help}</span>{/if}</span>
  <span class="switch" data-on={checked} aria-hidden="true"></span>
</button>
