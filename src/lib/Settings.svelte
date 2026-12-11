<script lang="ts">
  import { onMount } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { api } from "./api";
  import { app, reloadConfig } from "./store.svelte";
  import { t, setLanguage } from "./i18n.svelte";
  import type { AppConfig } from "./types";
  import General from "./SettingsGeneral.svelte";
  import Appearance from "./SettingsAppearance.svelte";
  import Servers from "./SettingsServers.svelte";
  import Expert from "./SettingsExpert.svelte";

  type Tab = "general" | "appearance" | "servers" | "expert";
  let tab = $state<Tab>("general");
  let draft = $state<AppConfig>(structuredClone($state.snapshot(app.config!)) as AppConfig);
  let message = $state("");
  let ok = $state(true);

  // The language applies at once (preview); it is saved with the rest.
  $effect(() => setLanguage(draft.language));
  $effect(() => {
    getCurrentWindow().setTitle(t("settings.title"));
  });

  async function save() {
    try {
      const saved = await api.saveConfig($state.snapshot(draft) as AppConfig);
      draft = structuredClone(saved) as AppConfig;
      ok = true;
      message = t("settings.saved");
    } catch (e) {
      ok = false;
      message = t("settings.saveFailed", { error: String(e) });
    }
  }

  /** After an import the whole config changes: reload the draft from the backend. */
  async function replaceDraft(cfg: AppConfig) {
    draft = structuredClone(cfg) as AppConfig;
    await reloadConfig();
  }

  onMount(() => {
    const t0 = setTimeout(() => (message = ""), 0);
    return () => clearTimeout(t0);
  });
</script>

<div class="settings">
  <nav class="tabs">
    {#each ["general", "appearance", "servers", "expert"] as id}
      <button class:active={tab === id} onclick={() => (tab = id as Tab)}>{t(`settings.tab.${id}`)}</button>
    {/each}
  </nav>

  <main>
    {#if tab === "general"}
      <General bind:draft onimported={replaceDraft} />
    {:else if tab === "appearance"}
      <Appearance bind:draft />
    {:else if tab === "servers"}
      <Servers bind:draft />
    {:else}
      <Expert bind:draft />
    {/if}
  </main>

  <footer>
    <span class="hint">{t("settings.hint")}</span>
    <span class="msg" class:bad={!ok}>{message}</span>
    <button class="btn primary" onclick={save}>{t("settings.save")}</button>
  </footer>
</div>
