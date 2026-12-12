<script lang="ts">
  // One thin bar: label left, value right (like the macOS Activity Monitor), optional second line.
  // `inner` (0..1 of the whole track) draws a second colour inside the filled part, from its left edge.
  // `plain` keeps the fill blue at any level; `bar={false}` shows label and value only.
  let {
    label,
    fraction,
    value,
    sub = "",
    inner = null,
    plain = false,
    bar = true,
    valueClass = "",
    title = "",
  }: {
    label: string;
    fraction: number;
    value: string;
    sub?: string;
    inner?: number | null;
    plain?: boolean;
    bar?: boolean;
    valueClass?: string;
    title?: string;
  } = $props();
  const clamp = (n: number) => Math.min(Math.max(Number.isFinite(n) ? n : 0, 0), 1);
  const f = $derived(clamp(fraction));
  const level = $derived(plain ? "" : f > 0.9 ? "hot" : f > 0.75 ? "warm" : "");
  const hasInner = $derived(inner != null && inner > 0);
  // share of the blue part taken by the inner segment (never wider than the blue part)
  const innerShare = $derived(hasInner && f > 0 ? Math.min(clamp(inner!) / f, 1) : 1);
</script>

<div class="stat" {title}>
  <span class="lbl" title={label}>{label}</span>
  {#if bar}
    <span class="bar"
      ><span class="fill {level}" class:has-inner={hasInner} style:width="{f * 100}%"
        >{#if hasInner}<span class="inner" style:width="{innerShare * 100}%"></span>{/if}</span
      ></span
    >
  {:else}
    <span class="bar-gap"></span>
  {/if}
  <span class="val {valueClass}">{value}</span>
</div>
{#if sub}<div class="stat-sub">{sub}</div>{/if}
