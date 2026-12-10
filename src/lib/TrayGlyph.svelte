<script lang="ts">
  // Preview of the three tray icons (same shapes as scripts/make-icons.py).
  let { name }: { name: string } = $props();
  const id = $derived(`m-${name}`);
</script>

<svg viewBox="0 0 64 64" width="34" height="34" aria-hidden="true">
  <mask {id}>
    <rect width="64" height="64" fill="white" />
    {#if name === "stack"}
      <!-- no holes -->
    {:else if name === "drive"}
      <rect x="13" y="26.5" width="38" height="1.6" fill="black" />
      <circle cx="47" cy="40" r="2.6" fill="black" />
      <rect x="14" y="39" width="10" height="2" rx="1" fill="black" />
    {:else}
      {#each [17, 32, 47] as cy}
        <rect x="18" y={cy - 1} width="12" height="2" rx="1" fill="black" />
        <circle cx="46" cy={cy} r="2.3" fill="black" />
      {/each}
    {/if}
  </mask>
  <g fill="currentColor" mask="url(#{id})">
    {#if name === "stack"}
      <rect x="19" y="12" width="26" height="11" rx="4" />
      <rect x="13" y="26.5" width="38" height="11" rx="4" />
      <rect x="6" y="41" width="52" height="11" rx="4" />
    {:else if name === "drive"}
      <rect x="7" y="16" width="50" height="32" rx="7" />
    {:else}
      {#each [17, 32, 47] as cy}
        <rect x="8" y={cy - 6.4} width="48" height="12.8" rx="4" />
      {/each}
    {/if}
  </g>
</svg>
