<script lang="ts">
  import { onMount } from "svelte";
  import { api } from "./api";
  import { t, errText } from "./i18n.svelte";
  import type { AppConfig, PowerPerms, ServerConfig } from "./types";
  import HelpModal from "./HelpModal.svelte";
  import Dot from "./Dot.svelte";

  let { draft = $bindable() }: { draft: AppConfig } = $props();

  type Check = { state: "loading" } | { state: "error"; text: string } | { state: "ok"; perms: PowerPerms };
  let checks = $state<Record<string, Check>>({});
  /** server whose "How to enable" help is open */
  let help = $state<ServerConfig | null>(null);

  const DEFAULT_TOKEN = "root@pam!homelabtray";

  /** Runs only while this tab is open (never in the background). The check uses the SAVED servers. */
  async function check(s: ServerConfig) {
    checks[s.id] = { state: "loading" };
    try {
      checks[s.id] = { state: "ok", perms: await api.checkPowerPermissions(s.id) };
    } catch (e) {
      const code = String(e);
      const text = code === "unknown server" ? t("expert.unsaved") : t("expert.checkFailed", { error: errText(code) });
      checks[s.id] = { state: "error", text };
    }
  }

  onMount(() => draft.servers.forEach(check));

  const missing = (c: Check | undefined) => c?.state === "ok" && (!c.perms.guest || !c.perms.node);

  /** The token id goes inside single quotes in a shell command: drop anything that could break out. */
  const tokenOf = (s: ServerConfig) => (s.tokenId.trim() || DEFAULT_TOKEN).replace(/['\\\n\r]/g, "");
  const cmds = (s: ServerConfig) =>
    `pveum role add HomeLabTrayPower --privs "VM.PowerMgmt Sys.PowerMgmt"\npveum acl modify / --tokens '${tokenOf(s)}' --roles HomeLabTrayPower`;
  const undo = (s: ServerConfig) => `pveum acl delete / --tokens '${tokenOf(s)}' --roles HomeLabTrayPower`;
</script>

<div class="form">
  <p class="note">{t("expert.warning")}</p>
  <label class="check">
    <input type="checkbox" bind:checked={draft.expert.enabled} />
    <span>{t("expert.enable")}</span>
  </label>

  <fieldset class="box" disabled={!draft.expert.enabled}>
    <legend>{t("expert.boxFeatures")}</legend>
    <label class="check">
      <input type="checkbox" bind:checked={draft.expert.guestPower} />
      <span>{t("expert.guestPower")}</span>
    </label>
    <label class="check">
      <input type="checkbox" bind:checked={draft.expert.nodePower} />
      <span>{t("expert.nodePower")}</span>
    </label>
    <p class="note">{t("expert.nodeNote")}</p>
    <label class="check">
      <input type="checkbox" bind:checked={draft.expert.diskHealth} />
      <span>{t("expert.diskHealth")}</span>
    </label>
    <p class="note">{t("expert.diskHealthNote")}</p>
  </fieldset>
  <div class="legend">
    <span><Dot color="green" size={0.6} />{t("expert.legendOk")}</span>
    <span><Dot color="yellow" size={0.6} />{t("expert.legendWarn")}</span>
    <span><Dot color="red" size={0.6} />{t("expert.legendBad")}</span>
  </div>

  <fieldset class="box">
    <legend>{t("expert.boxPermissions")}</legend>
    <p class="note">{t("expert.permissionsNote")}</p>
    {#each draft.servers as s (s.id)}
      {@const c = checks[s.id]}
      <div class="perm">
        <strong class="grow">{s.name || s.host || t("servers.new")}</strong>
        {#if !c || c.state === "loading"}
          <span class="note">{t("expert.checking")}</span>
        {:else if c.state === "error"}
          <span class="note bad">{c.text}</span>
        {:else}
          {#each [[t("expert.permGuest"), c.perms.guest], [t("expert.permNode"), c.perms.node]] as [label, ok]}
            <span class={ok ? "ok" : "no"} title={ok ? t("expert.allowed") : t("expert.notAllowed")}>
              {ok ? "✓" : "✗"} {label}
            </span>
          {/each}
        {/if}
        {#if missing(c)}
          <button class="btn" onclick={() => (help = s)}>{t("expert.howEnable")}</button>
        {/if}
        <button class="btn" disabled={c?.state === "loading"} onclick={() => check(s)}>{t("expert.recheck")}</button>
      </div>
    {:else}
      <p class="note">{t("expert.noServers")}</p>
    {/each}
  </fieldset>
</div>

{#if help}
  <HelpModal
    title={t("help.power.title")}
    intro={[t("help.power.intro1"), t("help.power.intro2")]}
    code={cmds(help)}
    outro={[t("help.power.outro1"), t("help.power.outro2")]}
    onclose={() => (help = null)}
  >
    {#snippet extra()}
      <div class="codebox"><pre>{undo(help!)}</pre></div>
    {/snippet}
  </HelpModal>
{/if}
