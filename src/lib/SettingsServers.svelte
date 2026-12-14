<script lang="ts">
  import { api } from "./api";
  import { app } from "./store.svelte";
  import { t, errText } from "./i18n.svelte";
  import type { AppConfig, ServerConfig } from "./types";
  import Eye from "@lucide/svelte/icons/eye";
  import EyeOff from "@lucide/svelte/icons/eye-off";
  import Plus from "@lucide/svelte/icons/plus";
  import Minus from "@lucide/svelte/icons/minus";
  import HelpModal from "./HelpModal.svelte";
  import composeText from "../../extras/docker-reader/docker-compose.yml?raw";

  // Port taken from the compose file (left number of the "ports:" mapping).
  const composePort = /^\s*-\s*"?(\d+):\d+"?/m.exec(composeText.slice(composeText.indexOf("ports:")))?.[1] ?? "9403";
  let showHelp = $state(false);
  const TEMP_CMD =
    "curl -fsSL https://raw.githubusercontent.com/locohub-it/homelab-tray/main/extras/temp-reader/install.sh | bash";
  /** server whose temperature-reader help is open */
  let tempHelp = $state<ServerConfig | null>(null);
  /** "https://10.0.0.5:8006/x" -> "10.0.0.5" */
  const hostOnly = (h: string) => h.trim().replace(/^https?:\/\//, "").replace(/[/?#].*$/, "").replace(/:\d+$/, "");

  let { draft = $bindable() }: { draft: AppConfig } = $props();

  // Per-server UI state (never saved).
  let revealed = $state<Record<string, boolean>>({});
  let messages = $state<Record<string, { text: string; bad: boolean }>>({});
  let pendingFp = $state<Record<string, string>>({});
  let confirmRemove = $state<Record<string, boolean>>({});
  let busy = $state<Record<string, boolean>>({});

  function newId(): string {
    const chars = "abcdefghijklmnopqrstuvwxyz0123456789";
    let s = "srv-";
    for (let i = 0; i < 6; i++) s += chars[Math.floor(Math.random() * chars.length)];
    return s;
  }

  function addServer() {
    draft.servers.push({ id: newId(), name: "", host: "", tokenId: "", fingerprint: "", sshUser: "root" });
  }

  function removeServer(id: string) {
    draft.servers = draft.servers.filter((s) => s.id !== id);
    confirmRemove[id] = false;
  }

  async function fetchFp(s: ServerConfig) {
    busy[s.id] = true;
    messages[s.id] = { text: t("servers.fetching"), bad: false };
    try {
      pendingFp[s.id] = await api.fetchFingerprint(s.host);
      messages[s.id] = { text: "", bad: false };
    } catch (e) {
      messages[s.id] = { text: t("servers.fetchFailed", { error: errText(String(e)) }), bad: true };
    } finally {
      busy[s.id] = false;
    }
  }

  function trust(s: ServerConfig) {
    s.fingerprint = pendingFp[s.id];
    delete pendingFp[s.id];
  }

  async function sshKey(s: ServerConfig) {
    try {
      await api.setupSshKey(s.host, s.sshUser);
      messages[s.id] = { text: t("servers.sshKeyStarted"), bad: false };
    } catch (e) {
      messages[s.id] = { text: t("servers.sshKeyFailed", { error: String(e) }), bad: true };
    }
  }

  async function test(s: ServerConfig) {
    busy[s.id] = true;
    messages[s.id] = { text: t("servers.testing"), bad: false };
    try {
      const n = await api.testConnection($state.snapshot(s) as ServerConfig);
      messages[s.id] = { text: t("servers.testOk", { count: n }), bad: false };
    } catch (e) {
      messages[s.id] = { text: t("servers.testFailed", { error: errText(String(e)) }), bad: true };
    } finally {
      busy[s.id] = false;
    }
  }

  // "Show under" choices come from the last data the panel loaded.
  const guestOptions = $derived(
    app.snapshot.sections.flatMap((sec) => sec.rows.map((r) => ({ id: r.id, label: `${sec.name} / ${r.name}` }))),
  );
  function optionsFor(current: string) {
    return current && !guestOptions.some((o) => o.id === current)
      ? [...guestOptions, { id: current, label: current }]
      : guestOptions;
  }
</script>

<div class="form">
  {#each draft.servers as s (s.id)}
    <fieldset class="box">
      <legend>{s.name || t("servers.new")}</legend>

      <div class="field"><label for="n-{s.id}">{t("servers.name")}</label><input id="n-{s.id}" bind:value={s.name} /></div>
      <div class="field">
        <label for="h-{s.id}">{t("servers.address")}</label>
        <input id="h-{s.id}" bind:value={s.host} placeholder={t("servers.addressPlaceholder")} />
      </div>
      <div class="field">
        <label for="u-{s.id}">{t("servers.sshUser")}</label>
        <input id="u-{s.id}" bind:value={s.sshUser} placeholder="root" />
      </div>
      <div class="field">
        <label for="t-{s.id}">{t("servers.tokenId")}</label>
        <input id="t-{s.id}" bind:value={s.tokenId} placeholder="root@pam!homelabtray" />
      </div>
      <div class="field">
        <label for="s-{s.id}">{t("servers.secret")}</label>
        <input
          id="s-{s.id}"
          type={revealed[s.id] ? "text" : "password"}
          bind:value={s.tokenSecret}
          autocomplete="off"
          placeholder={s.hasSecret ? t("servers.secretSaved") : t("servers.secretEmpty")}
        />
        <button
          class="icon-btn"
          title={revealed[s.id] ? t("servers.hideSecret") : t("servers.showSecret")}
          onclick={() => (revealed[s.id] = !revealed[s.id])}
        >
          {#if revealed[s.id]}<EyeOff size={15} />{:else}<Eye size={15} />{/if}
        </button>
      </div>
      <div class="field">
        <label for="f-{s.id}">{t("servers.fingerprint")}</label>
        <input id="f-{s.id}" class="mono" bind:value={s.fingerprint} placeholder="AA:BB:CC:…" />
      </div>
      <div class="field">
        <label class="wrap" for="tr-{s.id}">{t("servers.tempReader")}</label>
        <input id="tr-{s.id}" bind:value={s.tempReaderUrl} placeholder={t("servers.tempReaderPlaceholder")} />
        <button class="btn" onclick={() => (tempHelp = s)}>{t("help.howTo")}</button>
      </div>

      {#if pendingFp[s.id]}
        <div class="trust">
          <p>{t("servers.fingerprintFound")}</p>
          <code>{pendingFp[s.id]}</code>
          <div class="actions">
            <button class="btn primary" onclick={() => trust(s)}>{t("servers.trust")}</button>
            <button class="btn" onclick={() => delete pendingFp[s.id]}>{t("servers.cancel")}</button>
          </div>
        </div>
      {/if}

      <div class="actions indent">
        <button class="btn" disabled={busy[s.id] || !s.host.trim()} onclick={() => fetchFp(s)}>{t("servers.fetchFingerprint")}</button>
        <button class="btn" disabled={busy[s.id] || !s.host.trim()} onclick={() => test(s)}>{t("servers.test")}</button>
        <button class="btn" disabled={!s.host.trim()} title={t("servers.sshKeyHint")} onclick={() => sshKey(s)}>
          {t("servers.sshKey")}
        </button>
        <span class="spacer"></span>
        {#if confirmRemove[s.id]}
          <span class="note">{t("servers.removeConfirm", { name: s.name || t("servers.new") })}</span>
          <button class="btn danger" onclick={() => removeServer(s.id)}>{t("servers.removeYes")}</button>
          <button class="btn" onclick={() => (confirmRemove[s.id] = false)}>{t("servers.cancel")}</button>
        {:else}
          <button class="icon-btn" title={t("servers.remove")} onclick={() => (confirmRemove[s.id] = true)}><Minus size={16} /></button>
        {/if}
      </div>
      {#if messages[s.id]?.text}
        <p class="note indent" class:bad={messages[s.id].bad}>{messages[s.id].text}</p>
      {/if}
    </fieldset>
  {/each}

  <button class="btn" onclick={addServer}><Plus size={14} /> {t("servers.add")}</button>

  <hr />
  <h3>{t("docker.title")}</h3>
  <button class="btn help-link" onclick={() => (showHelp = true)}>{t("help.howTo")}</button>
  {#each draft.dockerHosts as d, i (i)}
    <fieldset class="box">
      <div class="field"><label for="dn-{i}">{t("docker.name")}</label><input id="dn-{i}" bind:value={d.name} /></div>
      <div class="field">
        <label for="du-{i}">{t("docker.url")}</label>
        <input id="du-{i}" bind:value={d.url} placeholder="http://10.0.0.3:2380" />
      </div>
      <div class="field">
        <label for="da-{i}">{t("docker.showUnder")}</label>
        {#if guestOptions.length === 0}
          <input id="da-{i}" bind:value={d.attachTo} placeholder="server-id/100" />
        {:else}
          <select id="da-{i}" bind:value={d.attachTo}>
            <option value="">{t("docker.none")}</option>
            {#each optionsFor(d.attachTo) as o}
              <option value={o.id}>{o.label}</option>
            {/each}
          </select>
        {/if}
        <button class="icon-btn" title={t("docker.remove")} onclick={() => draft.dockerHosts.splice(i, 1)}><Minus size={16} /></button>
      </div>
    </fieldset>
  {/each}
  <button class="btn" onclick={() => draft.dockerHosts.push({ name: "", url: "", attachTo: "" })}>
    <Plus size={14} /> {t("docker.add")}
  </button>
</div>

{#if tempHelp}
  {@const sug = `http://${hostOnly(tempHelp.host) || "<proxmox-ip>"}:9402/temps`}
  <HelpModal
    title={t("help.temp.title")}
    intro={[t("help.temp.intro")]}
    code={TEMP_CMD}
    outro={[t("help.temp.then", { url: sug })]}
    onclose={() => (tempHelp = null)}
  >
    {#snippet extra()}
      <button
        class="btn help-link"
        onclick={() => {
          if (tempHelp) tempHelp.tempReaderUrl = sug;
          tempHelp = null;
        }}>{t("help.useAddress")}</button
      >
    {/snippet}
  </HelpModal>
{/if}

{#if showHelp}
  <HelpModal
    title={t("help.docker.title")}
    intro={[t("help.docker.intro1"), t("help.docker.intro2")]}
    code={composeText}
    outro={[t("help.docker.add", { port: composePort }), t("help.docker.port")]}
    onclose={() => (showHelp = false)}
  />
{/if}
