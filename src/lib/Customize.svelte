<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { api } from "./api";
  import { app } from "./store.svelte";
  import { t } from "./i18n.svelte";
  import { pickerIcons } from "./icons";
  import Icon from "./Icon.svelte";
  import type { CustomizeTarget, TempChoice } from "./types";
  import { num, tempName } from "./fmt";
  import HelpModal from "./HelpModal.svelte";

  const GPU_CMD =
    "curl -fsSL https://raw.githubusercontent.com/locohub-it/homelab-tray/main/extras/gpu-reader/install.sh | bash";
  let showHelp = $state(false);

  let target = $state<CustomizeTarget | null>(null);
  let name = $state("");
  let icon = $state(""); // "" = automatic
  let url = $state("");
  let ip = $state("");
  let gpu = $state("");
  let error = $state("");
  // Temperature sensors of a server (only when it has a temperature reader URL)
  let sensors = $state<TempChoice[]>([]);
  let sensorsState = $state<"none" | "loading" | "ok" | "error">("none");
  let sensorsLoaded = $state(false); // false = nothing to save (reader did not answer)

  /** Loads the stored values for a row into the form. */
  function load(tg: CustomizeTarget) {
    target = tg;
    const c = app.config!;
    name = c.names[tg.key] ?? "";
    icon = c.icons[tg.key] ?? "";
    url = c.urlOverrides[tg.key] ?? "";
    ip = c.ipOverrides[tg.key] ?? "";
    gpu = c.gpuMonitors[tg.key] ?? "";
    error = "";
    sensors = [];
    sensorsLoaded = false;
    sensorsState = "none";
    if (tg.kind === "server" && c.servers.find((s) => s.id === tg.key)?.tempReaderUrl?.trim()) {
      sensorsState = "loading";
      api
        .getTempSensors(tg.key)
        .then((list) => {
          if (target?.key !== tg.key) return;
          sensors = list;
          sensorsLoaded = list.length > 0;
          sensorsState = list.length ? "ok" : "error";
        })
        .catch(() => {
          if (target?.key === tg.key) sensorsState = "error";
        });
    }
  }

  const impossible = (c: number) => c <= 0 || c > 105;
  const setAll = (on: boolean) => (sensors = sensors.map((s) => ({ ...s, shown: on })));

  $effect(() => {
    getCurrentWindow().setTitle(t("customize.title"));
  });

  onMount(() => {
    api.getCustomizeTarget().then((tg) => tg && load(tg));
    const un = listen<CustomizeTarget>("customize-target", (e) => load(e.payload));
    return () => un.then((f) => f());
  });

  const isGuest = $derived(target?.kind === "guest");

  // Best known IP of this guest: manual override first, then what the panel read from Proxmox.
  const guestIp = $derived.by(() => {
    if (!target) return "";
    const manual = ip.trim();
    if (manual) return manual;
    for (const sec of app.snapshot.sections) {
      const row = sec.rows.find((r) => r.id === target!.key);
      if (row?.ip) return row.ip;
    }
    return "";
  });
  const suggestedUrl = $derived(`http://${guestIp || "<guest-ip>"}:9401/gpu`);

  async function save(reset: boolean) {
    if (!target) return;
    try {
      await api.saveCustomization(
        target.key,
        reset ? "" : name,
        reset ? "" : icon,
        isGuest ? (reset ? "" : url) : null,
        isGuest ? (reset ? "" : ip) : null,
        isGuest ? (reset ? "" : gpu) : null,
        target.kind === "server" ? (reset ? {} : sensorsLoaded ? Object.fromEntries(sensors.map((s) => [s.key, s.shown])) : null) : null,
      );
      await getCurrentWindow().close();
    } catch (e) {
      error = String(e);
    }
  }
</script>

<div class="settings">
  <main>
    {#if target}
      <div class="form">
        <div class="field col">
          <span class="label">{t("customize.original")}</span>
          <span>{target.original}</span>
        </div>
        <div class="field col">
          <label class="label" for="c-name">{t("customize.name")}</label>
          <input id="c-name" bind:value={name} placeholder={t("customize.namePlaceholder")} />
        </div>
        <div class="field col">
          <span class="label">{t("customize.icon")}</span>
          <div class="icon-grid">
            <button class="icon-cell" class:on={icon === ""} title={t("customize.auto")} onclick={() => (icon = "")}>
              {t("customize.autoShort")}
            </button>
            {#each pickerIcons as n (n)}
              <button class="icon-cell" class:on={icon === n} title={n} onclick={() => (icon = n)}>
                <Icon name={n} size={18} />
              </button>
            {/each}
          </div>
        </div>
        {#if isGuest}
          <div class="field col">
            <label class="label" for="c-url">{t("customize.url")}</label>
            <input id="c-url" bind:value={url} placeholder="http://192.168.1.50:8123" />
            <p class="note">{t("customize.urlHint")}</p>
          </div>
          <div class="field col">
            <label class="label" for="c-ip">{t("customize.ip")}</label>
            <input id="c-ip" bind:value={ip} placeholder="192.168.1.50" />
            <p class="note">{t("customize.ipHint")}</p>
          </div>
          <div class="field col">
            <label class="label" for="c-gpu">{t("customize.gpu")}</label>
            <div class="actions" style="width: 100%">
              <input id="c-gpu" style="flex: 1" bind:value={gpu} placeholder="http://192.168.1.50:9401/gpu" />
              <button class="btn" onclick={() => (showHelp = true)}>{t("help.howTo")}</button>
            </div>
            <p class="note">{t("customize.gpuHint")}</p>
          </div>
        {/if}
        {#if sensorsState !== "none"}
          <div class="field col">
            <span class="label">{t("customize.temps")}</span>
            <p class="note">{t("customize.tempsHint")}</p>
            {#if sensorsState === "loading"}
              <p class="note">{t("customize.tempsLoading")}</p>
            {:else if sensorsState === "error"}
              <p class="note bad">{t("customize.tempsError")}</p>
            {:else}
              <div class="actions">
                <button class="btn" onclick={() => setAll(true)}>{t("customize.tempsAll")}</button>
                <button class="btn" onclick={() => setAll(false)}>{t("customize.tempsNone")}</button>
              </div>
              <div class="sensor-list">
                {#each sensors as s (s.key)}
                  <label class="sensor">
                    <input type="checkbox" bind:checked={s.shown} />
                    <span class="sn">{tempName(s.chip, s.label)}</span>
                    <span class="sv" class:off={!s.shown}>{num(s.celsius, 0)} °C</span>
                    <span class="sr">{s.chip} · {s.label}{impossible(s.celsius) ? ` · ${t("customize.tempsImpossible")}` : ""}</span>
                  </label>
                {/each}
              </div>
            {/if}
          </div>
        {/if}
        {#if error}<p class="note bad">{error}</p>{/if}
      </div>
    {/if}
  </main>
  <footer>
    <button class="btn" onclick={() => save(true)}>{t("customize.reset")}</button>
    <span class="hint"></span>
    <button class="btn primary" onclick={() => save(false)}>{t("customize.save")}</button>
  </footer>
</div>

{#if showHelp}
  <HelpModal
    title={t("help.gpu.title")}
    intro={[t("help.gpu.intro")]}
    code={GPU_CMD}
    outro={[t("help.gpu.then", { url: suggestedUrl })]}
    onclose={() => (showHelp = false)}
  >
    {#snippet extra()}
      {#if guestIp}
        <button
          class="btn help-link"
          onclick={() => {
            gpu = suggestedUrl;
            showHelp = false;
          }}>{t("help.useAddress")}</button
        >
      {/if}
    {/snippet}
  </HelpModal>
{/if}

<style>
  .sensor-list { display: flex; flex-direction: column; gap: 0.55em; width: 100%; }
  .sensor { display: grid; grid-template-columns: auto 1fr auto; column-gap: 0.6em; align-items: center; cursor: pointer; }
  .sensor input { margin: 0; }
  .sn { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sv { font-variant-numeric: tabular-nums; font-weight: 600; }
  .sv.off { color: var(--muted); font-weight: 400; }
  .sr { grid-column: 2 / 4; color: var(--muted); font-size: 12px; line-height: 1.3; }
</style>
