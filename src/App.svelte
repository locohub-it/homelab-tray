<script lang="ts">
  import { onMount } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { initStore, app } from "./lib/store.svelte";
  import Panel from "./lib/Panel.svelte";
  import Settings from "./lib/Settings.svelte";
  import Customize from "./lib/Customize.svelte";

  const label = getCurrentWindow().label;
  onMount(() => {
    initStore();
  });
</script>

{#if app.config}
  {#if label === "settings"}
    <Settings />
  {:else if label === "customize"}
    <Customize />
  {:else}
    <Panel />
  {/if}
{/if}
