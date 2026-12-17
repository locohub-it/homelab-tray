<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import Pin from "@lucide/svelte/icons/pin";
  import PinOff from "@lucide/svelte/icons/pin-off";
  import RefreshCw from "@lucide/svelte/icons/refresh-cw";
  import SettingsIcon from "@lucide/svelte/icons/settings";
  import ExternalLink from "@lucide/svelte/icons/external-link";
  import { api } from "./api";
  import { app } from "./store.svelte";
  import { t, errText } from "./i18n.svelte";
  import { TYPE_ICON } from "./icons";
  import { displayName, iconOf, secIcon } from "./rowinfo";
  import DetachedCard from "./DetachedCard.svelte";
  import Icon from "./Icon.svelte";
  import Dot from "./Dot.svelte";
  import Stats from "./Stats.svelte";
  import { DISK_REASONS } from "./fmt";
  import type { ContainerDisk, ContainerRow, GuestRow, LiveData, Section } from "./types";

  const scale = $derived(Math.min(Math.max(app.config?.textScale ?? 1.2, 0.8), 1.8));
  const pinned = $derived(app.config?.pinned ?? false);
  const snap = $derived(app.snapshot);
  const flagged = $derived(new Set(snap.flagged ?? []));
  const maxH = Math.floor(window.screen.availHeight * 0.8);

  let panelEl: HTMLDivElement;

  // ---- expanded rows + live stats (polled every 3 s only while something is open and the panel is visible)
  let expanded = $state<Record<string, boolean>>({});
  let live = $state<Record<string, LiveData>>({});
  let visible = $state(false);
  // The window shows the detached card instead of the panel (decided by the backend). Then only the card polls.
  let cardMode = $state(false);
  const cardId = $derived(app.config?.detached ?? null);
  const showCard = $derived(cardMode && !!cardId);

  // Container size + guest disk: asked once each time a running container row is opened (not polled).
  let disk = $state<Record<string, ContainerDisk>>({});
  const diskTurn: Record<string, number> = {};

  function toggle(id: string) {
    expanded[id] = !expanded[id];
    if (!expanded[id]) {
      delete live[id];
      delete disk[id];
      diskTurn[id] = (diskTurn[id] ?? 0) + 1; // a late answer for the old opening is ignored
    }
  }

  function toggleContainer(key: string, c: ContainerRow) {
    toggle(key);
    if (!expanded[key]) return;
    if (!c.running) {
      // Nothing to ask: if it starts while open, the disk row stays hidden instead of loading forever.
      disk[key] = { size: null, guestUsed: null, guestTotal: null };
      return;
    }
    const turn = (diskTurn[key] = (diskTurn[key] ?? 0) + 1);
    api
      .getContainerDisk(key)
      .catch(() => ({ size: null, guestUsed: null, guestTotal: null }) as ContainerDisk)
      .then((d) => {
        if (expanded[key] && diskTurn[key] === turn) disk[key] = d;
      });
  }

  $effect(() => {
    const ids = Object.keys(expanded).filter((k) => expanded[k]);
    if (!visible || showCard || ids.length === 0) return;
    let stopped = false;
    let busy = false;
    const tick = async () => {
      if (busy) return;
      busy = true;
      try {
        const r = await api.getLive(ids);
        if (!stopped) for (const [k, v] of Object.entries(r)) live[k] = v;
      } catch {
        /* next tick retries */
      } finally {
        busy = false;
      }
    };
    tick();
    const h = setInterval(tick, 3000);
    return () => {
      stopped = true;
      clearInterval(h);
    };
  });

  function timeText(ms: number | null): string {
    if (!ms) return t("panel.neverUpdated");
    return t("panel.updatedAt", { time: new Date(ms).toLocaleTimeString() });
  }

  const open = (url: string | null) => url && api.openUrl(url);

  function rowTitle(r: GuestRow): string {
    return [
      displayName(r.id, r.name),
      `VMID ${r.vmid} · ${r.kind === "vm" ? "VM" : "LXC"}`,
      `IP ${r.ip ?? "—"}`,
      t("panel.clickDetails"),
    ].join("\n");
  }

  function containerTitle(c: ContainerRow): string {
    return [c.name, "Docker", containerDetail(c) || t("panel.noPort"), t("panel.clickDetails")].join("\n");
  }

  function containerDetail(c: ContainerRow): string {
    if (!c.url) return "";
    try {
      const u = new URL(c.url);
      return u.port ? `:${u.port}` : u.hostname;
    } catch {
      return "";
    }
  }

  /** Texts of the expert mode commands (only used when the backend adds those menu items). */
  function powerTexts(): Record<string, string> {
    const out: Record<string, string> = {
      "guests.one": t("power.guests.one"),
      "guests.many": t("power.guests.many", { count: "{count}" }),
      cancel: t("power.cancel"),
      forbidden: t("power.forbidden", { action: "{action}" }),
      failed: t("power.failed", { action: "{action}", error: "{error}" }),
      errorTitle: t("app.name"),
    };
    for (const a of ["start", "shutdown", "reboot", "stop", "nodeReboot", "nodeShutdown"]) {
      for (const part of ["menu", "title", "body", "doing"]) out[`${a}.${part}`] = t(`power.${a}.${part}`, { name: "{name}" });
    }
    return out;
  }

  // ---- right click: native menu built by the backend, texts translated here
  function ctx(e: MouseEvent, kind: "guest" | "server" | "container", id: string, parent: string | null = null) {
    e.preventDefault();
    e.stopPropagation();
    api
      .showContextMenu(kind, id, parent, {
        open: t("ctx.open", { url: "{url}" }),
        openProxmox: t("ctx.openProxmox"),
        copyIp: t("ctx.copyIp"),
        ssh: t("ctx.ssh"),
        customize: t("ctx.customize"),
        detach: t("ctx.detach"),
        power: powerTexts(),
      })
      .catch(() => {});
  }

  /** Enter / Space on a focused row act like a click. */
  function keyAct(e: KeyboardEvent, fn: () => void) {
    if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      fn();
    }
  }

  // Tray menu and notification texts are translated here (the backend does not know the locales).
  $effect(() => {
    if (!app.config) return;
    api.setLabels({
      show: t("tray.show"),
      refresh: t("tray.refresh"),
      settings: t("tray.settings"),
      quit: t("tray.quit"),
      notifStopped: t("notif.stopped", { name: "{name}" }),
      notifNoResponse: t("notif.noResponse", { name: "{name}" }),
      notifServer: t("notif.server", { server: "{server}" }),
      notifServerError: t("notif.serverError", { server: "{server}", error: "{error}" }),
      notifGone: t("notif.gone"),
      errorTitle: t("app.name"),
      notifResourceTitle: t("notif.resourceTitle", { name: "{name}", metric: "{metric}", value: "{value}" }),
      notifResourceBody: t("notif.resourceBody", { server: "{server}", limit: "{limit}", minutes: "{minutes}" }),
      metricCpu: t("stats.cpu"),
      metricRam: t("stats.ram"),
      metricDisk: t("stats.disk"),
      notifDiskWarn: t("notif.diskWarn", { server: "{server}" }),
      notifDiskBad: t("notif.diskBad", { server: "{server}" }),
      notifDiskBody: t("notif.diskBody", { label: "{label}", reasons: "{reasons}" }),
      diskReasons: Object.fromEntries(DISK_REASONS.map((c) => [c, t(`disks.reason.${c}`, { n: "{n}" })])),
    });
  });

  // Window height follows the content.
  let lastW = 0;
  let lastH = 0;
  function report() {
    if (!panelEl) return;
    const h = Math.ceil(panelEl.getBoundingClientRect().height);
    const w = Math.ceil(panelEl.getBoundingClientRect().width);
    if (h !== lastH || w !== lastW) {
      lastH = h;
      lastW = w;
      api.resizePanel(w, h);
    }
  }
  onMount(() => {
    const ro = new ResizeObserver(report);
    ro.observe(panelEl);
    report();
    const un1 = listen("panel-shown", () => report());
    const un2 = listen<boolean>("panel-visible", (e) => (visible = e.payload));
    const un3 = listen<boolean>("panel-mode", (e) => (cardMode = e.payload));
    // The first events may have been sent before we listened (card shown at start-up).
    Promise.all([un2, un3]).then(() =>
      api.getPanelState().then((st) => {
        cardMode = st.card;
        visible = st.visible;
      }),
    );
    return () => {
      ro.disconnect();
      un1.then((f) => f());
      un2.then((f) => f());
      un3.then((f) => f());
    };
  });
</script>

<div class="panel" bind:this={panelEl} style:--s={scale} style:max-height="{maxH}px">
  {#if showCard && cardId}
    <DetachedCard id={cardId} />
  {:else}
  <header data-tauri-drag-region={pinned ? "" : undefined} class:draggable={pinned}>
    <div class="title" data-tauri-drag-region={pinned ? "" : undefined}>
      <strong data-tauri-drag-region={pinned ? "" : undefined}>{t("app.name")}</strong>
      <span class="sub" data-tauri-drag-region={pinned ? "" : undefined}>
        {snap.loading && !snap.lastUpdate ? t("panel.loading") : timeText(snap.lastUpdate)}
      </span>
    </div>
    <div class="tools">
      <button class="icon-btn" title={pinned ? t("panel.unpin") : t("panel.pin")} onclick={() => api.setPinned(!pinned)}>
        {#if pinned}<Pin size={14} />{:else}<PinOff size={14} />{/if}
      </button>
      <button class="icon-btn" title={t("panel.refresh")} onclick={() => api.refreshNow()}>
        <RefreshCw size={14} class={snap.loading ? "spin" : ""} />
      </button>
      <button class="icon-btn" title={t("panel.settings")} onclick={() => api.openSettings()}>
        <SettingsIcon size={14} />
      </button>
    </div>
  </header>

  <div class="content">
    {#if snap.sections.length === 0}
      <div class="empty">
        <p>{snap.loading ? t("panel.loading") : t("panel.noServers")}</p>
        {#if !snap.loading}
          <button class="btn" onclick={() => api.openSettings()}>{t("panel.openSettings")}</button>
        {/if}
      </div>
    {:else}
      {#each snap.sections as sec (sec.id)}
        {@render section(sec)}
      {/each}
    {/if}
  </div>
  {/if}
</div>

{#snippet section(sec: Section)}
  {@const sid = `srv:${sec.id}`}
  <section class="card">
    <div
      class="sec-head"
      role="button"
      tabindex="0"
      title={sec.error ? (sec.errorDetail ?? errText(sec.error)) : t("panel.clickDetails")}
      onclick={() => toggle(sid)}
      onkeydown={(e) => keyAct(e, () => toggle(sid))}
      oncontextmenu={(e) => ctx(e, "server", sec.id)}
    >
      <Icon name={secIcon(sec.id)} size={13} class="muted" />
      <span class="sec-name">{displayName(sec.id, sec.name).toUpperCase()}</span>
      <Dot color={sec.error || flagged.has(sid) ? "red" : "green"} />
    </div>
    {#if expanded[sid]}
      <Stats kind="server" section={sec} data={live[sid]} />
    {/if}
    {#if sec.error}
      <p class="err" title={sec.errorDetail ?? ""}>{errText(sec.error)}</p>
    {/if}
    {#each sec.rows as r (r.id)}
      <div
        class="row"
        role="button"
        tabindex="0"
        title={rowTitle(r)}
        onclick={() => toggle(r.id)}
        onkeydown={(e) => keyAct(e, () => toggle(r.id))}
        oncontextmenu={(e) => ctx(e, "guest", r.id)}
      >
        <Icon name={r.kind === "vm" ? TYPE_ICON.vm : TYPE_ICON.lxc} size={11} class="muted" />
        <Icon name={iconOf(r.id, r.name, r.kind)} size={17} />
        <span class="name">{displayName(r.id, r.name)}</span>
        <span class="spacer"></span>
        {#if r.ip}<span class="ip">{r.ip}</span>{/if}
        <button
          class="go icon-btn"
          title={r.urlIsProxmox ? t("panel.openProxmox") : t("panel.open", { url: r.url })}
          onclick={(e) => {
            e.stopPropagation();
            open(r.url);
          }}
        >
          <ExternalLink size={13} />
        </button>
        <Dot color={r.running ? "green" : flagged.has(r.id) ? "red" : "gray"} />
      </div>
      {#if expanded[r.id]}
        <Stats kind="guest" row={r} data={live[r.id]} />
      {/if}
      {#each r.containers ?? [] as c (c.id)}
        {@const key = `docker:${c.dockerHost}/${c.name}`}
        {@const ckey = `c:${r.id}|${c.id}`}
        <div
          class="row sub-row"
          role="button"
          tabindex="0"
          title={containerTitle(c)}
          onclick={() => toggleContainer(ckey, c)}
          onkeydown={(e) => keyAct(e, () => toggleContainer(ckey, c))}
          oncontextmenu={(e) => ctx(e, "container", c.id, r.id)}
        >
          <Icon name={TYPE_ICON.docker} size={11} class="muted" />
          <Icon name={iconOf(key, c.name, "docker")} size={15} />
          <span class="name small">{displayName(key, c.name)}</span>
          <span class="spacer"></span>
          {#if containerDetail(c)}<span class="ip">{containerDetail(c)}</span>{/if}
          {#if c.url}
            <button
              class="go icon-btn"
              title={t("panel.open", { url: c.url })}
              onclick={(e) => {
                e.stopPropagation();
                open(c.url);
              }}
            >
              <ExternalLink size={13} />
            </button>
          {:else}
            <!-- keeps the IP / port text and the dot aligned with rows that have the button -->
            <span class="go icon-btn ph" aria-hidden="true"><ExternalLink size={13} /></span>
          {/if}
          <Dot color={c.running ? "green" : flagged.has(ckey) ? "red" : "gray"} size={0.5} />
        </div>
        {#if expanded[ckey]}
          <Stats kind="container" running={c.running} data={live[ckey]} disk={disk[ckey]} />
        {/if}
      {/each}
      {#if r.dockerError}
        <p class="err sub-err">{errText(r.dockerError)}</p>
      {/if}
    {/each}
  </section>
{/snippet}
