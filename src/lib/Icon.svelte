<script lang="ts">
  import { registry } from "./icons";
  let { name, size = 16, class: cls = "" }: { name: string; size?: number; class?: string } = $props();
  const C = $derived(registry[name] ?? registry["square-dashed"]);
</script>

<C {size} class={cls} strokeWidth={1.8} />
