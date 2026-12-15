<script lang="ts">
  import { m } from '../paraglide/messages';
  import Vinyl from '../player/island/Vinyl.svelte';
  import Avatar from './Avatar.svelte';
  import Panel from './Panel.svelte';
  import type { Track, User } from './users';

  /**
   * "Connessi ora": who is online, with the record that turns while a track plays and stops
   * when it is paused. `nowplaying.changed` reloads the list, so the rows follow the players.
   */
  let { users, tracks }: { users: User[]; tracks: Track[] } = $props();

  const byId = $derived(new Map(tracks.map((track) => [track.id, track])));
  type Row = { key: string; user: User; entry?: User['now_playing'][number] };
  // One client can play on several devices at once, so the index keeps the keys apart.
  const rows: Row[] = $derived(
    users
      .filter((user) => user.online || user.now_playing.length > 0)
      .flatMap((user): Row[] =>
        user.now_playing.length === 0
          ? [{ key: `${user.id}`, user }]
          : user.now_playing.map((entry, i) => ({ key: `${user.id}-${i}`, user, entry }))
      )
  );

  const cover = (track?: Track) =>
    track?.cover_hash
      ? `/api/images/album/${track.album_id}?size=64&v=${track.cover_hash}`
      : undefined;
  const line = (track?: Track) =>
    track
      ? [track.title, track.artists.map((a) => a.name).join(', ')].filter(Boolean).join(' · ')
      : '';
</script>

<Panel title={m.users_summary_online()} level={2}>
  {#if rows.length === 0}
    <p class="muted">{m.users_playing_none()}</p>
  {:else}
    <ul>
      {#each rows as { key, user, entry } (key)}
        {@const track = entry && byId.get(entry.track_id)}
        <li>
          {#if entry}
            <Vinyl
              src={cover(track)}
              seed={String(entry.track_id)}
              size={40}
              spinning={entry.state === 'playing'}
            />
          {:else}
            <Avatar id={user.id} name={user.display_name} />
          {/if}
          <span class="text">
            <span class="name">{user.display_name}</span>
            {#if entry}<span class="track">{line(track)}</span>{/if}
          </span>
          <span class="state" class:playing={entry?.state === 'playing'}>
            {#if !entry}
              {m.users_status_online()}
            {:else if entry.state === 'playing'}
              {m.users_state_playing()}
            {:else}
              {m.users_state_paused()}
            {/if}
          </span>
        </li>
      {/each}
    </ul>
  {/if}
</Panel>

<style>
  ul {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    gap: var(--space-3);
  }

  .text {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }

  /* A long name with no space wraps instead of covering the state. */
  .name {
    overflow-wrap: anywhere;
    font-weight: 600;
  }

  .track {
    overflow: hidden;
    color: var(--text-muted);
    font-size: var(--font-size-sm);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .state {
    color: var(--text-subtle);
    font-size: var(--font-size-sm);
  }

  .state.playing {
    color: var(--accent);
  }

  .muted {
    margin: 0;
    color: var(--text-muted);
  }
</style>
