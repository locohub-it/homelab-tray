<script lang="ts">
  import { onMount } from "svelte";
  import { enable, disable, isEnabled } from "@tauri-apps/plugin-autostart";
  import { api } from "./api";
  import { t, languages } from "./i18n.svelte";
  import type { AppConfig, TerminalInfo } from "./types";

  let { draft = $bindable(), onimported }: { draft: AppConfig; onimported: (c: AppConfig) => void } = $props();

  let launchOn = $state(false);
  let launchMsg = $state("");
  let terminals = $state<TerminalInfo[]>([]);
  let terminalsLoaded = $state(false);
  let pendingImport = $state<string | null>(null);
  let cfgMsg = $state("");
  let cfgBad = $state(false);

  onMount(async () => {
    try {
      launchOn = await isEnabled();
    } catch {
      /* autostart not available (dev build) */
    }
    try {
      terminals = await api.listTerminals();
    } catch {
      terminals = [];
    }
    terminalsLoaded = true;
    // Nothing chosen (or the chosen one is gone): show / use the first installed terminal.
    if (terminals.length && !terminals.some((x) => x.id === draft.terminalApp)) draft.terminalApp = terminals[0].id;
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

  const baseName = (p: string) => p.split(/[\\/]/).pop() ?? p;

  function say(text: string, bad = false) {
    cfgMsg = text;
    cfgBad = bad;
  }

  async function pickImport() {
    say("");
    try {
      pendingImport = await api.pickConfigFile();
    } catch (e) {
      say(t("general.importFailed", { error: String(e) }), true);
    }
  }

  async function doImport() {
    const path = pendingImport!;
    pendingImport = null;
    try {
      onimported(await api.importConfig(path));
      say(t("general.imported"));
    } catch (e) {
      say(t("general.importFailed", { error: String(e) }), true);
    }
  }

  async function doExport() {
    say("");
    try {
      const path = await api.exportConfig();
      if (path) say(t("general.exported", { path }));
    } catch (e) {
      say(t("general.exportFailed", { error: String(e) }), true);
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
    <select id="terminal" bind:value={draft.terminalApp} disabled={terminals.length === 0}>
      {#each terminals as x (x.id)}
        <option value={x.id}>{x.name}</option>
      {/each}
    </select>
  </div>
  {#if terminalsLoaded && terminals.length === 0}<p class="note bad">{t("general.terminalNone")}</p>{/if}

  <div class="field">
    <label for="lang">{t("general.language")}</label>
    <select id="lang" bind:value={draft.language}>
      <option value="auto">{t("general.languageAuto")}</option>
      {#each languages as l}
        <option value={l.code}>{l.name}</option>
      {/each}
    </select>
  </div>

  <fieldset class="box">
    <legend>{t("general.configuration")}</legend>
    <p class="note">{t("general.configNote")}</p>
    {#if pendingImport}
      <p>{t("general.importConfirm", { file: baseName(pendingImport) })}</p>
      <div class="actions">
        <button class="btn danger" onclick={doImport}>{t("general.importReplace")}</button>
        <button class="btn" onclick={() => (pendingImport = null)}>{t("servers.cancel")}</button>
      </div>
    {:else}
      <div class="actions">
        <button class="btn" onclick={pickImport}>{t("general.import")}</button>
        <button class="btn" onclick={doExport}>{t("general.export")}</button>
        <button class="btn" onclick={() => api.openConfigFile()}>{t("general.openConfig")}</button>
      </div>
    {/if}
    <p class="note">{t("general.exportNote")}</p>
    {#if cfgMsg}<p class="note" class:bad={cfgBad}>{cfgMsg}</p>{/if}
  </fieldset>
</div>
