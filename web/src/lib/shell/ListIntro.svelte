<script lang="ts">
  import ListFilters from './ListFilters.svelte';
  import ListSummary from './ListSummary.svelte';

  let {
    stats,
    genres,
    genre,
    total,
    onpick,
    genreLabel,
    allLabel
  }: {
    stats: readonly { label: string; value?: string }[];
    genres: readonly [string, number][];
    genre: string | null;
    total: number;
    onpick: (genre: string | null) => void;
    genreLabel: string;
    allLabel: string;
  } = $props();

  const facts = $derived(
    stats.flatMap(({ label, value }): [string, string][] =>
      value === undefined ? [] : [[label, value]]
    )
  );
</script>

{#if facts.length}
  <ListSummary inline {facts} />
{/if}
{#if genres.length}
  <ListFilters
    label={genreLabel}
    items={[
      { key: null, label: allLabel, count: total },
      ...genres.map(([name, count]) => ({ key: name, label: name, count }))
    ]}
    selected={genre}
    {onpick}
  />
{/if}
