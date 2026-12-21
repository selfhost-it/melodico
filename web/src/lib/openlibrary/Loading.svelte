<script lang="ts">
  import Skeleton from '../components/Skeleton.svelte';
  let { label }: { label: string } = $props();
</script>

<div aria-busy="true">
  {label}
  <Skeleton height="48px" /><Skeleton height="48px" /><Skeleton height="48px" />
</div>

<style>
  div {
    display: grid;
    gap: 12px;
    color: var(--text-muted);
  }
</style>
