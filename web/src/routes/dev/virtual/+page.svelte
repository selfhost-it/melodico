<script lang="ts">
  import type { PageProps } from './$types';

  let { data }: PageProps = $props();
</script>

<svelte:head><title>Virtual lists · melodico</title></svelte:head>

<data.Demo />
