<script lang="ts">
  let { title, note }: { title: string; note: string } = $props()
</script>

<section>
  <h1>{title}</h1>
  <p class="muted">{note}</p>
</section>
