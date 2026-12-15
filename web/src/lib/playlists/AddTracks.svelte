<script lang="ts">
  import { api } from '../api';
  import type { components } from '../api/schema';
  import Button from '../components/Button.svelte';
  import Dialog from '../components/Dialog.svelte';
  import TextField from '../components/TextField.svelte';
  import { toast } from '../components/toast.svelte';
  import { formatClock } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import { addTracks, change } from './edit';

  type Found = components['schemas']['SearchTrack'];

  /**
   * "Aggiungi brani": search the library, tick the tracks, add them at the end of the playlist in the
   * order they were ticked. The ticks stay while the search changes.
   */
  let {
    open = $bindable(false),
    playlist
  }: { open?: boolean; playlist: { id: number; name: string } } = $props();

  let q = $state('');
  let found: Found[] = $state([]);
  let searched = $state(false);
  let chosen: Found[] = $state([]);
  let timer: ReturnType<typeof setTimeout> | undefined;

  function search() {
    clearTimeout(timer);
    timer = setTimeout(async () => {
      const term = q.trim();
      const query = { q: term, types: 'track', limit: 30 };
      const data = term ? (await api.GET('/api/search', { params: { query } })).data : undefined;
      // An answer to an older search comes too late.
      if (term !== q.trim()) return;
      found = data?.tracks ?? [];
      searched = !!term;
    }, 200);
  }

  const ticked = (id: number) => chosen.some((t) => t.id === id);

  function toggle(track: Found) {
    chosen = ticked(track.id) ? chosen.filter((t) => t.id !== track.id) : [...chosen, track];
  }

  async function add() {
    const count = chosen.length;
    const ids = chosen.map((t) => t.id);
    if (!(await change(() => addTracks(playlist.id, ids)))) return;
    toast(m.playlist_tracks_added({ count, name: playlist.name }));
    open = false;
  }

  // Closed, it forgets the search and the ticks.
  $effect(() => {
    if (open) return;
    q = '';
    found = [];
    chosen = [];
    searched = false;
  });
</script>

<Dialog bind:open title={m.playlist_add_tracks()} closeLabel={m.close()}>
  <div class="body">
    <TextField
      label={m.playlist_search()}
      type="search"
      autocomplete="off"
      bind:value={q}
      oninput={search}
    />
    {#if found.length}
      <ul class="results" aria-label={m.playlist_search()}>
        {#each found as track (track.id)}
          <li>
            <label class="result">
              <input type="checkbox" checked={ticked(track.id)} onchange={() => toggle(track)} />
              <span class="text">
                <span class="title">{track.title}</span>
                <span class="sub">{[track.artist, track.album].filter(Boolean).join(' · ')}</span>
              </span>
              <span class="time">{formatClock(track.duration_ms / 1000)}</span>
            </label>
          </li>
        {/each}
      </ul>
    {:else if searched}
      <p class="none">{m.playlist_search_none()}</p>
    {/if}
    <div class="buttons">
      <Button variant="primary" disabled={!chosen.length} onclick={() => void add()}>
        {m.playlist_add_selected({ count: chosen.length })}
      </Button>
    </div>
  </div>
</Dialog>

<style>
  .body {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  .results {
    max-height: min(50vh, 420px);
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }

  .result {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    padding: 8px 10px;
    border-radius: var(--radius-md);
    cursor: pointer;
  }

  .result:hover {
    background: var(--white-05);
  }

  .result input {
    width: 18px;
    height: 18px;
    accent-color: var(--accent);
  }

  .text {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }

  .title,
  .sub {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .sub,
  .time,
  .none {
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }

  .none {
    margin: 0;
  }

  .buttons {
    display: flex;
    justify-content: flex-end;
  }
</style>
