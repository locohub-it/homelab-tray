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
  import { iconFor, registry, TYPE_ICON } from "./icons";
  import Icon from "./Icon.svelte";
  import Dot from "./Dot.svelte";
  import type { ContainerRow, GuestRow, Section } from "./types";

  const scale = $derived(Math.min(Math.max(app.config?.textScale ?? 1.2, 0.8), 1.8));
  const pinned = $derived(app.config?.pinned ?? false);
  const snap = $derived(app.snapshot);
  const maxH = Math.floor(window.screen.availHeight * 0.8);

  let panelEl: HTMLDivElement;

  function displayName(key: string, original: string): string {
    const n = (app.config?.names[key] ?? "").trim();
    return n || original;
  }
  const iconOf = (key: string, original: string) => iconFor(original, app.config?.icons[key]);
  const secIcon = (id: string) => {
    const c = app.config?.icons[id];
    return c && registry[c] ? c : TYPE_ICON.server;
  };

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
      r.urlIsProxmox ? t("panel.openProxmox") : t("panel.open", { url: r.url }),
    ].join("\n");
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

  // Tray menu texts are translated here (the backend does not know the locales).
  $effect(() => {
    if (!app.config) return;
    api.setTrayLabels({
      show: t("tray.show"),
      refresh: t("tray.refresh"),
      settings: t("tray.settings"),
      quit: t("tray.quit"),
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
    const un = listen("panel-shown", () => report());
    return () => {
      ro.disconnect();
      un.then((f) => f());
    };
  });
</script>

<div class="panel" bind:this={panelEl} style:--s={scale} style:max-height="{maxH}px">
  <header>
    <div class="title">
      <strong>{t("app.name")}</strong>
      <span class="sub">{snap.loading && !snap.lastUpdate ? t("panel.loading") : timeText(snap.lastUpdate)}</span>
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
</div>

{#snippet section(sec: Section)}
  <section class="card">
    <div class="sec-head">
      <Icon name={secIcon(sec.id)} size={13} class="muted" />
      <span class="sec-name">{displayName(sec.id, sec.name).toUpperCase()}</span>
      <Dot color={sec.error ? "red" : "green"} />
    </div>
    {#if sec.error}
      <p class="err">{errText(sec.error)}</p>
    {/if}
    {#each sec.rows as r (r.id)}
      <button class="row" title={rowTitle(r)} onclick={() => open(r.url)}>
        <Icon name={r.kind === "vm" ? TYPE_ICON.vm : TYPE_ICON.lxc} size={11} class="muted" />
        <Icon name={iconOf(r.id, r.name)} size={17} />
        <span class="name">{displayName(r.id, r.name)}</span>
        <span class="spacer"></span>
        {#if r.ip}<span class="ip">{r.ip}</span>{/if}
        <span class="go"><ExternalLink size={13} /></span>
        <Dot color={r.running ? "green" : "gray"} />
      </button>
      {#each r.containers ?? [] as c (c.id)}
        {@const key = `docker:${c.id}`}
        <button
          class="row sub-row"
          title={`${c.name}\nDocker\n${containerDetail(c) || t("panel.noPort")}`}
          disabled={!c.url}
          onclick={() => open(c.url)}
        >
          <Icon name={TYPE_ICON.docker} size={11} class="muted" />
          <Icon name={iconOf(key, c.name)} size={15} />
          <span class="name small">{displayName(key, c.name)}</span>
          <span class="spacer"></span>
          {#if containerDetail(c)}<span class="ip">{containerDetail(c)}</span>{/if}
          <Dot color={c.running ? "green" : "gray"} size={0.5} />
        </button>
      {/each}
      {#if r.dockerError}
        <p class="err sub-err">{errText(r.dockerError)}</p>
      {/if}
    {/each}
  </section>
{/snippet}
