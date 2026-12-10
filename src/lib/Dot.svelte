<script lang="ts">
  let { color = "gray", size = 0.62 }: { color?: "green" | "gray" | "red"; size?: number } = $props();
</script>

<span class="dot {color}" style:width="{size}em" style:height="{size}em"></span>
