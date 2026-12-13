<script lang="ts">
  import { t } from "./i18n.svelte";
  import type { AppConfig } from "./types";
  import TrayGlyph from "./TrayGlyph.svelte";

  let { draft = $bindable() }: { draft: AppConfig } = $props();
  const choices = ["rack", "stack", "drive", "chip", "home", "cube", "pulse", "cloud"];
  const pct = $derived(Math.round(draft.textScale * 100));
</script>

<div class="form">
  <fieldset class="box">
    <legend>{t("appearance.boxText")}</legend>
    <div class="field slider">
      <label for="size">{t("appearance.size")}</label>
      <span class="small-a">A</span>
      <input
        id="size"
        type="range"
        min="80"
        max="180"
        step="5"
        value={pct}
        oninput={(e) => (draft.textScale = Number(e.currentTarget.value) / 100)}
      />
      <span class="big-a">A</span>
      <span class="pct">{pct}%</span>
    </div>
  </fieldset>

  <fieldset class="box">
    <legend>{t("appearance.trayIcon")}</legend>
    <div class="choices">
      {#each choices as c}
        <button class="choice" class:on={draft.menuBarIcon === c} onclick={() => (draft.menuBarIcon = c)}>
          <TrayGlyph name={c} />
          <span>{t(`appearance.icon.${c}`)}</span>
        </button>
      {/each}
    </div>
  </fieldset>
</div>
