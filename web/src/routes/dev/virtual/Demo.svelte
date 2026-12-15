<script lang="ts">
  import Card from '../../../lib/components/Card.svelte';
  import AlphabetIndex from '../../../lib/virtual/AlphabetIndex.svelte';
  import { firstIndexByLetter, letterOf } from '../../../lib/virtual/letters';
  import VirtualGrid from '../../../lib/virtual/VirtualGrid.svelte';
  import VirtualTable from '../../../lib/virtual/VirtualTable.svelte';
  import { syntheticAlbums } from './synthetic';

  // Synthetic albums for development and the Playwright tests: 10,000 in the grid, more than a library
  // of 100,000 tracks holds (perf100k has 8,000), and 100,000 rows in the table, as the Tracks page.
  const albums = syntheticAlbums(10_000);
  const rows = syntheticAlbums(100_000);
  const first = firstIndexByLetter(albums.map((a) => a.title));
  let grid: { focusItem(index: number): Promise<void> } | undefined = $state();
  let active = $state(0);
  const columns = [
    { label: 'Title', width: 'minmax(0, 3fr)' },
    { label: 'Artist', width: 'minmax(0, 2fr)' },
    { label: 'Year', width: '64px', numeric: true },
    { label: 'Tracks', width: '64px', numeric: true }
  ];
</script>

<main lang="en">
  <h1>Virtual lists</h1>
  <section aria-labelledby="grid-title">
    <h2 id="grid-title">Grid</h2>
    <div class="with-index">
      <div class="box">
        <VirtualGrid bind:this={grid} bind:active items={albums} label="Albums">
          {#snippet item(album, tabindex)}
            <Card
              title={album.title}
              subtitle="{album.artist} · {album.year}"
              href="#album-{album.id}"
              playLabel="Play {album.title}"
              onplay={() => {}}
              {tabindex}
            />
          {/snippet}
        </VirtualGrid>
      </div>
      <AlphabetIndex
        {first}
        current={letterOf(albums[active].title)}
        label="Alphabetical index"
        emptyLabel="No album with this letter"
        onpick={(index) => grid?.focusItem(index)}
      />
    </div>
  </section>
  <section aria-labelledby="table-title">
    <h2 id="table-title">Table</h2>
    <div class="box">
      <VirtualTable {rows} {columns} label="Albums table">
        {#snippet cell(album, column, tabindex)}
          {#if column === 0}
            <a href="#album-{album.id}" {tabindex}>{album.title}</a>
          {:else if column === 1}
            {album.artist}
          {:else if column === 2}
            {album.year}
          {:else}
            {album.tracks}
          {/if}
        {/snippet}
      </VirtualTable>
    </div>
  </section>
</main>

<style>
  main {
    display: flex;
    flex-direction: column;
    gap: var(--space-8);
    max-width: 1200px;
    margin: 0 auto;
    padding: var(--space-8) var(--space-10);
  }

  h1,
  h2 {
    margin: 0;
  }

  section {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  .with-index {
    display: flex;
    gap: var(--space-6);
    align-items: flex-start;
  }

  .box {
    height: 640px;
  }

  .with-index .box {
    flex: 1;
    min-width: 0;
  }
</style>
