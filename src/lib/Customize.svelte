<script lang="ts">
  import { onMount } from "svelte";
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { api } from "./api";
  import { app } from "./store.svelte";
  import { t } from "./i18n.svelte";
  import { pickerIcons } from "./icons";
  import Icon from "./Icon.svelte";
  import type { CustomizeTarget } from "./types";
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
  }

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
