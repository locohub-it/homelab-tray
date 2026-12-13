<script lang="ts">
  import type { Snippet } from "svelte";
  import { t } from "./i18n.svelte";

  let {
    title,
    code,
    intro = [],
    outro = [],
    extra,
    onclose,
  }: {
    title: string;
    code: string;
    intro?: string[];
    outro?: string[];
    extra?: Snippet;
    onclose: () => void;
  } = $props();

  let copied = $state(false);

  async function copy() {
    let ok = false;
    try {
      await navigator.clipboard.writeText(code);
      ok = true;
    } catch {
      // Fallback for webviews without the async clipboard API.
      const ta = document.createElement("textarea");
      ta.value = code;
      ta.style.position = "fixed";
      ta.style.opacity = "0";
      document.body.appendChild(ta);
      ta.select();
      try {
        ok = document.execCommand("copy");
      } catch {
        ok = false;
      }
      ta.remove();
    }
    if (ok) {
      copied = true;
      setTimeout(() => (copied = false), 2000);
    }
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && onclose()} />

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="modal-back" onclick={(e) => e.target === e.currentTarget && onclose()}>
  <div class="modal" role="dialog" aria-modal="true" aria-label={title}>
    <h3>{title}</h3>
    <div class="modal-body">
      {#each intro as line}<p>{line}</p>{/each}
      <div class="codebox">
        <button class="btn copy" onclick={copy}>{copied ? t("help.copied") : t("help.copy")}</button>
        <pre>{code}</pre>
      </div>
      {#each outro as line}<p>{line}</p>{/each}
      {@render extra?.()}
    </div>
    <div class="actions end">
      <button class="btn primary" onclick={onclose}>{t("help.close")}</button>
    </div>
  </div>
</div>
