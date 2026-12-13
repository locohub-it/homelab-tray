<script lang="ts">
  import { t, errText } from "./i18n.svelte";
  import { bytes, diskLabel, diskReason, gpuLine, num, pair, pct, tempList, uptime } from "./fmt";
  import StatBar from "./StatBar.svelte";
  import Dot from "./Dot.svelte";
  import type { ContainerDisk, GuestRow, LiveData, Section } from "./types";

  let {
    kind,
    row,
    section,
    data,
    running = true,
    disk,
  }: {
    kind: "guest" | "server" | "container";
    row?: GuestRow;
    section?: Section;
    data?: LiveData;
    running?: boolean;
    /** container only: size + guest disk, asked once per opening (undefined = still loading) */
    disk?: ContainerDisk;
  } = $props();
  const g = $derived(data?.guest ?? null);
  const n = $derived(data?.node ?? null);
  const c = $derived(data?.container ?? null);
  const upNet = $derived(
    c
      ? [
          c.uptime != null ? t("stats.up", { time: uptime(c.uptime) }) : null,
          c.netRx != null ? `${t("stats.network")} ↓ ${bytes(c.netRx)} ↑ ${bytes(c.netTx ?? 0)}` : null,
        ]
          .filter(Boolean)
          .join(" · ")
      : "",
  );
  const temps = $derived(tempList(data?.temps ?? []));
</script>

<div class="stats" class:server={kind === "server"} class:sub={kind === "container"}>
  {#if kind === "container"}
    {#if !running}
      <p class="note">{t("stats.stopped")}</p>
    {:else if c}
      <StatBar label={t("stats.cpu")} fraction={c.cpuPct / (100 * c.cpus)} value={`${num(c.cpuPct, 0)}% · ${t("stats.cores", { n: c.cpus })}`} />
      <StatBar label={t("stats.ram")} fraction={c.memLimit > 0 ? c.memUsed / c.memLimit : 0} value={c.memLimit > 0 ? pair(c.memUsed, c.memLimit) : bytes(c.memUsed)} />
      {#if !disk}
        <!-- still loading: empty bar so the layout does not jump -->
        <StatBar label={t("stats.disk")} fraction={0} value="…" plain />
      {:else if disk.guestTotal != null && disk.guestTotal > 0}
        <StatBar
          label={t("stats.disk")}
          fraction={(disk.guestUsed ?? 0) / disk.guestTotal}
          inner={disk.size != null ? disk.size / disk.guestTotal : null}
          value={disk.size != null ? bytes(disk.size) : "—"}
          sub={disk.guestUsed != null ? t("stats.diskUsedOf", { used: bytes(disk.guestUsed), total: bytes(disk.guestTotal) }) : ""}
          title={t("stats.diskHint")}
          plain
        />
      {:else if disk.size != null}
        <StatBar label={t("stats.disk")} fraction={0} value={bytes(disk.size)} title={t("stats.diskHint")} bar={false} />
      {/if}
      {#if upNet}
        <p class="note">{upNet}</p>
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
      {#if data?.disks}
        <p class="note disk-title">{t("stats.disks")}</p>
        {#if data.disks.error}
          <p class="note" title={errText(data.disks.error)}>{t("disks.unavailable")}</p>
        {:else}
          {#each data.disks.items as d, i (i)}
            <div class="disk" title={[d.model, d.hours != null ? t("disks.hours", { n: d.hours }) : ""].filter(Boolean).join(" · ")}>
              <Dot color={d.level === "ok" ? "green" : d.level === "warn" ? "yellow" : d.level === "bad" ? "red" : "gray"} size={0.5} />
              <span class="dl">{diskLabel(d)}</span>
              <span class="dv {d.level}">
                {#if d.level === "ok"}
                  {d.lifeLeft != null ? t("disks.life", { n: d.lifeLeft }) : t("disks.ok")}
                {:else}
                  {t(`disks.${d.level}`)}
                {/if}
              </span>
            </div>
            {#if d.level === "warn" || d.level === "bad"}
              {#each d.reasons as r, j (j)}
                <div class="disk-sub">{diskReason(r)}</div>
              {/each}
            {/if}
          {/each}
        {/if}
      {/if}
      <p class="note">{t("stats.up", { time: uptime(n.uptime) })}</p>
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
