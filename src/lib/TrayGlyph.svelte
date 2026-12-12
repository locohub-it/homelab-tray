<script lang="ts">
  // Preview of the tray icons (same shapes as scripts/make-icons.py, 64 x 64 grid).
  let { name }: { name: string } = $props();
  const id = $derived(`m-${name}`);
  const pinsA = [24.3, 39.7];
</script>

<svg viewBox="0 0 64 64" width="34" height="34" aria-hidden="true">
  <mask {id}>
    <rect width="64" height="64" fill="white" />
    {#if name === "stack" || name === "pulse" || name === "cloud"}
      <!-- no holes -->
    {:else if name === "drive"}
      <rect x="13" y="26.5" width="38" height="1.6" fill="black" />
      <circle cx="47" cy="40" r="2.6" fill="black" />
      <rect x="14" y="39" width="10" height="2" rx="1" fill="black" />
    {:else if name === "chip"}
      <rect x="22.4" y="22.4" width="19.2" height="19.2" rx="1.9" fill="black" />
    {:else if name === "home"}
      <rect x="21.1" y="38.5" width="21.8" height="3.6" rx="1.3" fill="black" />
      <rect x="21.1" y="47.5" width="21.8" height="3.6" rx="1.3" fill="black" />
    {:else if name === "cube"}
      <g stroke="black" stroke-width="3.84" stroke-linecap="round" fill="none">
        <path d="M32 32 L5.8 18.6 M32 32 L58.2 18.6 M32 32 L32 59.5" />
      </g>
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
    {:else if name === "chip"}
      <rect x="14.7" y="14.7" width="34.6" height="34.6" rx="3.8" />
    {:else if name === "home"}
      <polygon points="32,5.1 61.4,33.3 2.6,33.3" stroke="currentColor" stroke-width="2.6" stroke-linejoin="round" />
      <rect x="10.9" y="32" width="42.2" height="25.6" rx="1.9" />
    {:else if name === "cube"}
      <polygon points="32,4.5 58.2,18.6 58.2,45.4 32,59.5 5.8,45.4 5.8,18.6" stroke="currentColor" stroke-width="3.2" stroke-linejoin="round" />
    {:else if name === "pulse"}
      <polyline
        points="4.5,33.3 19.2,33.3 25.6,12.8 36.5,51.2 43.5,33.3 59.5,33.3"
        fill="none"
        stroke="currentColor"
        stroke-width="8.3"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
    {:else if name === "cloud"}
      <rect x="6.4" y="33.3" width="51.2" height="19.2" rx="9.6" />
      <circle cx="21.1" cy="33.3" r="11.5" />
      <circle cx="37.1" cy="27.5" r="15.4" />
    {:else}
      {#each [17, 32, 47] as cy}
        <rect x="8" y={cy - 6.4} width="48" height="12.8" rx="4" />
      {/each}
    {/if}
  </g>
  {#if name === "chip"}
    <g fill="currentColor">
      <rect x="28.5" y="28.5" width="7" height="7" rx="1.3" />
      {#each pinsA as p}
        <rect x="3.2" y={p - 2.7} width="12.2" height="5.4" rx="1" />
        <rect x="48.6" y={p - 2.7} width="12.2" height="5.4" rx="1" />
        <rect x={p - 2.7} y="3.2" width="5.4" height="12.2" rx="1" />
        <rect x={p - 2.7} y="48.6" width="5.4" height="12.2" rx="1" />
      {/each}
    </g>
  {/if}
</svg>
