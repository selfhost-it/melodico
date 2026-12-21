<script lang="ts" generics="Key extends string | null">
  import Chip from '../components/Chip.svelte';

  let {
    label,
    items,
    selected,
    onpick
  }: {
    label: string;
    items: { key: Key; label: string; count?: number }[];
    selected: Key;
    onpick: (key: Key) => void;
  } = $props();
</script>

<div class="filters" role="group" aria-label={label}>
  {#each items as item (item.key)}
    <Chip pressed={selected === item.key} count={item.count} onclick={() => onpick(item.key)}>
      {item.label}
    </Chip>
  {/each}
</div>

<style>
  .filters {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    overflow-wrap: anywhere;
  }
</style>
