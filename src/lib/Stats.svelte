<script lang="ts">
  import { t } from "./i18n.svelte";
  import { bytes, gpuLine, pair, pct, uptime } from "./fmt";
  import StatBar from "./StatBar.svelte";
  import type { GuestRow, LiveData, Section } from "./types";

  let { kind, row, section, data }: { kind: "guest" | "server"; row?: GuestRow; section?: Section; data?: LiveData } = $props();
  const g = $derived(data?.guest ?? null);
  const n = $derived(data?.node ?? null);
</script>

<div class="stats" class:server={kind === "server"}>
  {#if kind === "server"}
    {#if section?.error}
      <p class="note">{t("stats.unreachable")}</p>
    {:else if n}
      <StatBar label={t("stats.cpu")} fraction={n.cpu} value={`${pct(n.cpu)} · ${t("stats.cores", { n: n.cpus })}`} />
      <StatBar label={t("stats.ram")} fraction={n.memTotal > 0 ? n.memUsed / n.memTotal : 0} value={pair(n.memUsed, n.memTotal)} />
      <p class="note">{t("stats.up", { time: uptime(n.uptime) })}</p>
      {#each data?.storages ?? [] as st (st.name)}
        <StatBar label={st.name} fraction={st.used / st.total} value={pair(st.used, st.total)} sub={t("stats.free", { size: bytes(st.avail) })} />
      {/each}
    {:else}
      <p class="note">{t("stats.loading")}</p>
    {/if}
  {:else if row}
    {#if !row.running}
      <p class="note">{t("stats.stopped")}</p>
    {:else if g}
      {#if !g.running}
        <p class="note">{t("stats.stopped")}</p>
      {:else}
        <StatBar label={t("stats.cpu")} fraction={g.cpu} value={`${pct(g.cpu)} · ${t("stats.cores", { n: g.cpus })}`} />
        <StatBar label={t("stats.ram")} fraction={g.maxmem > 0 ? g.mem / g.maxmem : 0} value={pair(g.mem, g.maxmem)} />
        {#if row.kind === "lxc" && g.maxdisk > 0}
          <StatBar
            label={t("stats.disk")}
            fraction={g.disk / g.maxdisk}
            value={pair(g.disk, g.maxdisk)}
            sub={t("stats.free", { size: bytes(Math.max(0, g.maxdisk - g.disk)) })}
          />
        {:else if g.maxdisk > 0}
          <p class="note">{t("stats.diskAssigned", { size: bytes(g.maxdisk) })}</p>
        {/if}
        <p class="note">
          {t("stats.up", { time: uptime(g.uptime) })} · {t("stats.network")} ↓ {bytes(g.netin)} ↑ {bytes(g.netout)}
        </p>
      {/if}
    {:else}
      <p class="note">{t("stats.loading")}</p>
    {/if}

    {#if row.running && data?.gpuConfigured}
      {#if data.gpus}
        {#each data.gpus as gpu, i (i)}
          <div class="gpu">
            <div class="gpu-name">{gpu.name}</div>
            {#if gpu.util != null}
              <StatBar label={t("stats.gpu")} fraction={gpu.util / 100} value={`${Math.round(gpu.util)}%`} />
            {/if}
            {#if gpu.memUsedMb != null && gpu.memTotalMb != null && gpu.memTotalMb > 0}
              <StatBar
                label={t("stats.vram")}
                fraction={gpu.memUsedMb / gpu.memTotalMb}
                value={pair(gpu.memUsedMb * 1048576, gpu.memTotalMb * 1048576)}
              />
            {/if}
            {#if gpuLine(gpu)}<p class="note">{gpuLine(gpu)}</p>{/if}
          </div>
        {/each}
      {:else}
        <p class="note">{t("stats.gpuUnreachable")}</p>
      {/if}
    {/if}
  {/if}
</div>
