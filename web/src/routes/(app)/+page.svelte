<script lang="ts">
  import { resolve } from '$app/paths';
  import { appBook } from '../../lib/audiobooks/player.svelte';
  import { can } from '../../lib/actions/actions';
  import Card from '../../lib/components/Card.svelte';
  import Icon from '../../lib/components/Icon.svelte';
  import { currentAlbum, nowOf, toggle } from '../../lib/albums/now';
  import { formatRelative } from '../../lib/i18n/format';
  import { artistName } from '../../lib/i18n/names';
  import { albumCover, greeting, welcome } from '../../lib/home/home';
  import MixTile from '../../lib/home/MixTile.svelte';
  import RadioTile from '../../lib/home/RadioTile.svelte';
  import ResumeTile from '../../lib/home/ResumeTile.svelte';
  import RhythmTile from '../../lib/home/RhythmTile.svelte';
  import Shelf from '../../lib/home/Shelf.svelte';
  import WeekTile from '../../lib/home/WeekTile.svelte';
  import { m } from '../../lib/paraglide/messages';
  import { getLocale } from '../../lib/paraglide/runtime';
  import { homeQuery, mixesQuery, resumeQuery } from '../../lib/home/queries';
  import PlaylistCard from '../../lib/playlists/PlaylistCard.svelte';
  import PageState from '../../lib/shell/PageState.svelte';
  import { meQuery } from '../../lib/shell/session';

  /**
   * The Home: the greeting and what is new, then the bento of the mixes,
   * "Riprendi", the last radio, the rhythm of listening and this week, then the albums added last and
   * the playlists of the user. Only the libraries of this account appear here.
   */
  const me = meQuery();
  const music = $derived(me.data?.libraries.includes('music') ?? false);
  const radio = $derived(me.data?.libraries.includes('radio') ?? false);
  const books = $derived(me.data?.libraries.includes('audiobooks') ?? false);
  const recent = resumeQuery(() => books);
  const player = appBook();
  // A new book can be playing before the first periodic save.
  const book = $derived(
    books ? (player.playing ? player.detail?.book : recent.data?.items[0]) : undefined
  );
  const home = homeQuery();
  const mixes = mixesQuery(() => music);
  const contribute = $derived(can(me.data).contribute);
  const now = new Date();
  const date = $derived(
    new Intl.DateTimeFormat(getLocale(), { weekday: 'long', day: 'numeric', month: 'long' }).format(
      now
    )
  );
  const playing = $derived(currentAlbum());
  const newAlbums = $derived(home.data?.welcome.new_albums ?? 0);
</script>

<svelte:head><title>{m.page_title({ page: m.nav_home() })}</title></svelte:head>

<header>
  <p class="date">{date}</p>
  <h1 class="page-title" tabindex="-1">
    {greeting(now.getHours())}{#if me.data}, <span class="name">{me.data.display_name}</span>{/if}
  </h1>
  {#if (home.data && music) || book}
    <p class="welcome">
      {welcome(music ? newAlbums : 0, !!book)}
    </p>
  {/if}
</header>

<PageState loading={home.isPending} error={home.isError} onretry={() => home.refetch()}>
  {#if home.data}
    {@const data = home.data}
    <div class="home">
      <div class="bento">
        {#if music}
          <MixTile
            rows={1 + Number(radio) + Number(!!book && !!data.resume)}
            mixes={mixes.data}
            loading={mixes.isPending}
            error={mixes.isError}
            onretry={() => mixes.refetch()}
          />
        {/if}
        {#if book}
          <ResumeTile {book} count={recent.data?.total} />
        {:else if books && !music && !radio}
          <PageState
            loading={recent.isPending}
            error={recent.isError}
            onretry={() => recent.refetch()}
          >
            <a class="btn btn-secondary browse" href={resolve('/(app)/audiobooks')}>
              {m.home_book_browse()}
            </a>
          </PageState>
        {/if}
        {#if music && (data.resume || !book)}
          <ResumeTile resume={data.resume} />
        {/if}
        {#if radio}<RadioTile station={data.last_radio} />{/if}
        {#if music}
          <RhythmTile rhythm={data.rhythm} />
          <WeekTile home={data} />
        {/if}
      </div>
      {#if music}
        <Shelf
          title={m.home_added()}
          href={resolve('/(app)/albums')}
          more={m.home_see_all_albums()}
        >
          {#each data.recently_added as album (album.id)}
            {@const target = {
              kind: 'album' as const,
              id: album.id,
              title: album.title,
              artist_id: album.artist_id,
              cover_hash: album.cover_hash
            }}
            {@const at = nowOf(album.id, playing)}
            <li>
              <Card
                title={album.title}
                subtitle={[
                  artistName(album.artist),
                  formatRelative(new Date(album.added_at * 1000), now)
                ]
                  .filter(Boolean)
                  .join(' · ')}
                href={resolve('/(app)/albums/[id]', { id: String(album.id) })}
                src={albumCover(album.id, album.cover_hash, 512)}
                playLabel={at === 'playing'
                  ? m.action_pause({ title: album.title })
                  : m.action_play({ title: album.title })}
                playing={at === 'playing'}
                current={at !== undefined}
                onplay={() => toggle(target, at)}
              />
            </li>
          {:else}
            <li class="none">{m.home_added_empty()}</li>
          {/each}
        </Shelf>
        <Shelf
          title={m.home_playlists()}
          href={resolve('/(app)/playlists')}
          more={m.home_see_all_playlists()}
        >
          {#each data.playlists as playlist (playlist.id)}
            <PlaylistCard {playlist} />
          {/each}
          {#if contribute}
            <li>
              <a class="new" href={resolve('/(app)/playlists')}>
                <span class="plus"><span><Icon name="plus" size={22} /></span></span>
                <span class="new-title">{m.home_new_playlist()}</span>
                <span class="new-hint">{m.home_new_playlist_hint()}</span>
              </a>
            </li>
          {:else if !data.playlists.length}
            <li class="none">{m.home_playlists_empty()}</li>
          {/if}
        </Shelf>
      {/if}
    </div>
  {/if}
</PageState>

<style>
  header {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin-bottom: var(--space-10);
  }

  .date {
    margin: 0;
    color: var(--text-muted);
    font-size: var(--font-size-md);
    font-weight: 500;
  }

  /* "giovedì 10 dicembre": the first letter of the day in capitals, as in the design. */
  .date::first-letter {
    text-transform: uppercase;
  }

  h1 {
    margin: 0;
    font-size: 3rem;
    line-height: 1;
  }

  .name {
    color: var(--accent);
    overflow-wrap: anywhere;
  }

  .welcome {
    margin: 6px 0 0;
    color: var(--text-3);
    font-size: 1rem;
  }

  .home {
    display: flex;
    flex-direction: column;
    gap: var(--space-10);
  }

  /* The container of the tiles: they stack in one column under 900 px of it (Tile.svelte). */
  .bento {
    container: bento / inline-size;
    display: grid;
    grid-template-columns: repeat(12, minmax(0, 1fr));
    gap: 20px;
  }

  .browse,
  .none {
    grid-column: 1 / -1;
    color: var(--text-muted);
  }

  .new {
    display: flex;
    flex-direction: column;
    gap: 2px;
    color: var(--text-3);
  }

  .plus {
    display: grid;
    place-items: center;
    aspect-ratio: 1;
    margin-bottom: 8px;
    border: 1.5px dashed var(--white-24);
    border-radius: var(--radius-xl);
    transition:
      border-color 0.2s ease,
      background 0.2s ease;
  }

  .plus span {
    display: grid;
    place-items: center;
    width: 52px;
    height: 52px;
    border-radius: 50%;
    background: var(--white-08);
    color: var(--text);
  }

  .new:hover .plus {
    border-color: var(--white-40);
    background: var(--white-04);
  }

  .new-title {
    color: var(--text);
    font-size: var(--font-size-lg);
    font-weight: 600;
  }

  .new-hint {
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }
</style>
