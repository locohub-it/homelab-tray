<script lang="ts">
  let { color = "gray", size = 0.62, title = "" }: { color?: "green" | "gray" | "red" | "yellow"; size?: number; title?: string } = $props();
</script>

<span class="dot {color}" style:width="{size}em" style:height="{size}em" {title}></span>
