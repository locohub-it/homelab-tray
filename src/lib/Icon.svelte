<script lang="ts">
  import { registry } from "./icons";
  // Unknown names fall back to a plain box, never to a placeholder square.
  let { name, size = 16, class: cls = "" }: { name: string; size?: number; class?: string } = $props();
  const C = $derived(registry[name] ?? registry["box"]);
</script>

<C {size} class={cls} strokeWidth={1.8} />
