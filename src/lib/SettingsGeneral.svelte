<script lang="ts">
  import { onMount } from "svelte";
  import { enable, disable, isEnabled } from "@tauri-apps/plugin-autostart";
  import { api } from "./api";
  import { t, languages } from "./i18n.svelte";
  import type { AppConfig } from "./types";

  let { draft = $bindable(), onimported }: { draft: AppConfig; onimported: (c: AppConfig) => void } = $props();

  let launchOn = $state(false);
  let launchMsg = $state("");
  let importPath = $state<string | null>(null);
  let confirmImport = $state(false);
  let importMsg = $state("");

  onMount(async () => {
    try {
      launchOn = await isEnabled();
    } catch {
      /* autostart not available (dev build) */
    }
    importPath = await api.proxmoxbarConfigPath();
  });

  async function setLaunch(on: boolean) {
    try {
      if (on) await enable();
      else await disable();
      launchMsg = "";
    } catch (e) {
      launchMsg = t("general.launchFailed", { error: String(e) });
    }
    try {
      launchOn = await isEnabled();
    } catch {
      launchOn = false;
    }
  }

  async function doImport() {
    confirmImport = false;
    try {
      onimported(await api.importConfig(importPath!));
      importMsg = t("general.imported");
    } catch (e) {
      importMsg = t("general.importFailed", { error: String(e) });
    }
  }
</script>

<div class="form">
  <label class="check">
    <input type="checkbox" bind:checked={draft.notifications} />
    <span>{t("general.notifications")}</span>
  </label>

  <label class="check">
    <input type="checkbox" checked={launchOn} onchange={(e) => setLaunch(e.currentTarget.checked)} />
    <span>{t("general.launchAtLogin")}</span>
  </label>
  {#if launchMsg}<p class="note bad">{launchMsg}</p>{/if}

  <div class="field">
    <label for="terminal">{t("general.terminal")}</label>
    <!-- STAGE B: list the terminals installed on this OS and use the choice for SSH. -->
    <select id="terminal" disabled>
      <option>{t("general.terminalDefault")}</option>
    </select>
  </div>
  <p class="note">{t("general.terminalSoon")}</p>

  <div class="field">
    <label for="lang">{t("general.language")}</label>
    <select id="lang" bind:value={draft.language}>
      <option value="auto">{t("general.languageAuto")}</option>
      {#each languages as l}
        <option value={l.code}>{l.name}</option>
      {/each}
    </select>
  </div>

  <hr />
  <div class="actions">
    <button class="btn" onclick={() => api.openConfigFile()}>{t("general.openConfig")}</button>
  </div>

  {#if importPath}
    <div class="box">
      <p class="note">{t("general.importHint")}</p>
      {#if confirmImport}
        <p>{t("general.importConfirm")}</p>
        <div class="actions">
          <button class="btn danger" onclick={doImport}>{t("general.import")}</button>
          <button class="btn" onclick={() => (confirmImport = false)}>{t("servers.cancel")}</button>
        </div>
      {:else}
        <div class="actions">
          <button class="btn" onclick={() => (confirmImport = true)}>{t("general.import")}</button>
          <span class="note">{importMsg}</span>
        </div>
      {/if}
    </div>
  {/if}
</div>
