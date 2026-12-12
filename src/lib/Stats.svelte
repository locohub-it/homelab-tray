<script lang="ts">
  import { t } from "./i18n.svelte";
  import { bytes, gpuLine, num, pair, pct, tempList, uptime } from "./fmt";
  import StatBar from "./StatBar.svelte";
  import type { GuestRow, LiveData, Section } from "./types";

  let {
    kind,
    row,
    section,
    data,
    running = true,
  }: { kind: "guest" | "server" | "container"; row?: GuestRow; section?: Section; data?: LiveData; running?: boolean } = $props();
  const g = $derived(data?.guest ?? null);
  const n = $derived(data?.node ?? null);
  const c = $derived(data?.container ?? null);
  const temps = $derived(tempList(data?.temps ?? []));
</script>

<div class="stats" class:server={kind === "server"} class:sub={kind === "container"}>
  {#if kind === "container"}
    {#if !running}
      <p class="note">{t("stats.stopped")}</p>
    {:else if c}
      <StatBar label={t("stats.cpu")} fraction={c.cpuPct / (100 * c.cpus)} value={`${num(c.cpuPct, 0)}% · ${t("stats.cores", { n: c.cpus })}`} />
      <StatBar label={t("stats.ram")} fraction={c.memLimit > 0 ? c.memUsed / c.memLimit : 0} value={c.memLimit > 0 ? pair(c.memUsed, c.memLimit) : bytes(c.memUsed)} />
      {#if c.uptime != null || c.netRx != null}
        <p class="note">
          {#if c.uptime != null}{t("stats.up", { time: uptime(c.uptime) })}{/if}{#if c.uptime != null && c.netRx != null}
            ·
          {/if}{#if c.netRx != null}{t("stats.network")} ↓ {bytes(c.netRx)} ↑ {bytes(c.netTx ?? 0)}{/if}
        </p>
      {/if}
      {#if c.blkRead != null}
        <p class="note">{t("stats.io", { read: bytes(c.blkRead), write: bytes(c.blkWrite ?? 0) })}</p>
      {/if}
      {#if c.mounts?.length}
        <div class="vols">
          <div class="vols-h">{t("stats.volumes")}</div>
          {#each c.mounts as m (m.destination)}
            {@const full = `${m.source} → ${m.destination}${m.readOnly ? ` (${t("stats.readOnly")})` : ""}`}
            <div class="vol" title={full}>
              <span class="vp"><span class="vs">{m.source}</span><span class="va">→</span><span class="vd">{m.destination}</span></span>
              {#if m.readOnly}<span class="ro">{t("stats.readOnly")}</span>{/if}
            </div>
          {/each}
        </div>
      {/if}
    {:else if data}
      <p class="note">{t("stats.containerUnavailable")}</p>
    {:else}
      <p class="note">{t("stats.loading")}</p>
    {/if}
  {:else if kind === "server"}
    {#if section?.error}
      <p class="note">{t("stats.unreachable")}</p>
    {:else if n}
      <StatBar label={t("stats.cpu")} fraction={n.cpu} value={`${pct(n.cpu)} · ${t("stats.cores", { n: n.cpus })}`} />
      <StatBar label={t("stats.ram")} fraction={n.memTotal > 0 ? n.memUsed / n.memTotal : 0} value={pair(n.memUsed, n.memTotal)} />
      <p class="note">{t("stats.up", { time: uptime(n.uptime) })}</p>
      {#each data?.storages ?? [] as st (st.name)}
        <StatBar label={st.name} fraction={st.used / st.total} value={pair(st.used, st.total)} sub={t("stats.free", { size: bytes(st.avail) })} />
      {/each}
      {#if temps.length}
        <div class="temps" title={t("stats.temps")}>
          {#each temps as x (x.name)}
            <span class="temp {x.level}"><span class="tn">{x.name}</span> {num(x.celsius, 0)} °C</span>
          {/each}
        </div>
      {/if}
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
