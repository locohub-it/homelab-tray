<script lang="ts">
  // One thin bar: label left, value right (like the macOS Activity Monitor), optional second line.
  let { label, fraction, value, sub = "" }: { label: string; fraction: number; value: string; sub?: string } = $props();
  const f = $derived(Math.min(Math.max(Number.isFinite(fraction) ? fraction : 0, 0), 1));
  const level = $derived(f > 0.9 ? "hot" : f > 0.75 ? "warm" : "");
</script>

<div class="stat">
  <span class="lbl" title={label}>{label}</span>
  <span class="bar"><span class="fill {level}" style:width="{f * 100}%"></span></span>
  <span class="val">{value}</span>
</div>
{#if sub}<div class="stat-sub">{sub}</div>{/if}
