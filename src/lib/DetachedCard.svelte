<script lang="ts">
  import ExternalLink from "@lucide/svelte/icons/external-link";
  import Undo2 from "@lucide/svelte/icons/undo-2";
  import { api } from "./api";
  import { app } from "./store.svelte";
  import { t } from "./i18n.svelte";
  import { TYPE_ICON } from "./icons";
  import { displayName, iconOf, resolveCard, secIcon } from "./rowinfo";
  import Icon from "./Icon.svelte";
  import Dot from "./Dot.svelte";
  import Stats from "./Stats.svelte";
  import type { ContainerDisk, LiveData } from "./types";

  // The small card the panel window turns into for one machine. It polls only that machine, every 3 s,
  // and only exists while the window is showing it (so nothing is polled when the card is not there).
  let { id }: { id: string } = $props();

  const target = $derived(resolveCard(id, app.snapshot.sections));
  const flagged = $derived(new Set(app.snapshot.flagged ?? []));
  let live = $state<Record<string, LiveData>>({});
  let disk = $state<ContainerDisk | undefined>();

  const view = $derived.by(() => {
    const tg = target;
    if (!tg) return null;
    if (tg.kind === "server") {
      const dot = tg.sec.error || flagged.has(id) ? "red" : "green";
      return { dot, icon: secIcon(tg.sec.id), name: displayName(tg.sec.id, tg.sec.name), sub: "", url: null, urlTitle: "" } as const;
    }
    const sub = displayName(tg.sec.id, tg.sec.name);
    if (tg.kind === "guest") {
      const r = tg.row;
      const dot = r.running ? "green" : flagged.has(r.id) ? "red" : "gray";
      const urlTitle = r.urlIsProxmox ? t("panel.openProxmox") : t("panel.open", { url: r.url });
      return { dot, icon: iconOf(r.id, r.name, r.kind), name: displayName(r.id, r.name), sub, url: r.url, urlTitle } as const;
    }
    const c = tg.c;
    const key = `docker:${c.dockerHost}/${c.name}`;
    const dot = c.running ? "green" : flagged.has(id) ? "red" : "gray";
    const urlTitle = c.url ? t("panel.open", { url: c.url }) : "";
    return { dot, icon: iconOf(key, c.name, "docker"), name: displayName(key, c.name), sub, url: c.url, urlTitle } as const;
  });

  const present = $derived(target !== null);
  // null when the card is not a container; otherwise whether it runs (the size is asked once, not polled)
  const containerRunning = $derived(target?.kind === "container" ? target.c.running : null);

  $effect(() => {
    if (!present) return;
    const ids = [id];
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

  $effect(() => {
    disk = undefined;
    if (containerRunning === null) return;
    if (!containerRunning) {
      disk = { size: null, guestUsed: null, guestTotal: null };
      return;
    }
    let stale = false;
    api
      .getContainerDisk(id)
      .catch(() => ({ size: null, guestUsed: null, guestTotal: null }) as ContainerDisk)
      .then((d) => {
        if (!stale) disk = d;
      });
    return () => {
      stale = true;
    };
  });
</script>

<div class="card-view">
  <div class="card-head" data-tauri-drag-region>
    {#if view}
      <Dot color={view.dot} />
      <Icon name={view.icon} size={17} />
      <span class="cname">{view.name}</span>
      {#if view.sub}<span class="csub">{view.sub}</span>{/if}
    {:else}
      <Icon name={TYPE_ICON.server} size={17} class="muted" />
    {/if}
    <span class="spacer"></span>
    {#if view?.url}
      <button class="icon-btn" title={view.urlTitle} onclick={() => view.url && api.openUrl(view.url)}>
        <ExternalLink size={14} />
      </button>
    {/if}
    <button class="icon-btn" title={t("card.back")} onclick={() => api.reattachCard()}>
      <Undo2 size={14} />
    </button>
  </div>
  {#if !target}
    <p class="note card-note">{t("card.notFound")}</p>
  {:else if target.kind === "server"}
    <Stats kind="server" section={target.sec} data={live[id]} />
  {:else if target.kind === "guest"}
    <Stats kind="guest" row={target.row} data={live[id]} />
  {:else}
    <Stats kind="container" running={target.c.running} data={live[id]} {disk} />
  {/if}
</div>
