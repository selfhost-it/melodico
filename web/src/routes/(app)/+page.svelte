<script lang="ts">
  import BooksSection from '../../lib/home/BooksSection.svelte';
  import { appBook } from '../../lib/audiobooks/player.svelte';
  import { can } from '../../lib/actions/actions';
  import AddedSection from '../../lib/home/AddedSection.svelte';
  import PlaylistsSection from '../../lib/home/PlaylistsSection.svelte';
  import { greeting, welcome } from '../../lib/home/home';
  import MixTile from '../../lib/home/MixTile.svelte';
  import RadioRow from '../../lib/home/RadioRow.svelte';
  import BookRow from '../../lib/home/BookRow.svelte';
  import RhythmTile from '../../lib/home/RhythmTile.svelte';
  import WeekTile from '../../lib/home/WeekTile.svelte';
  import { m } from '../../lib/paraglide/messages';
  import { getLocale } from '../../lib/paraglide/runtime';
  import { homeQuery, mixesQuery, homeBooksQuery } from '../../lib/home/queries';
  import PageState from '../../lib/shell/PageState.svelte';
  import { meQuery } from '../../lib/shell/session';

  /**
   * Music, radio and books follow this account's libraries.
   */
  const me = meQuery();
  const music = $derived(me.data?.libraries.includes('music') ?? false);
  const radio = $derived(me.data?.libraries.includes('radio') ?? false);
  const books = $derived(me.data?.libraries.includes('audiobooks') ?? false);
  const shelf = homeBooksQuery(() => books);
  const player = appBook();
  // A new book can be playing before the first periodic save.
  const book = $derived(
    books
      ? player.playing
        ? player.detail?.book
        : shelf.data?.find((b) => b.status === 'in_progress')
      : undefined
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
      {#if music || book || (radio && data.last_radio)}
        <div class="hero" class:single={!music}>
          {#if music}
            <div class="col">
              <MixTile
                mixes={mixes.data}
                loading={mixes.isPending}
                error={mixes.isError}
                onretry={() => mixes.refetch()}
              />
              <RhythmTile rhythm={data.rhythm} />
            </div>
          {/if}
          <div class="col">
            {#if book}
              <BookRow {book} />
            {/if}
            {#if radio && data.last_radio}<RadioRow station={data.last_radio} />{/if}
            {#if music}
              <WeekTile home={data} />
            {/if}
          </div>
        </div>
      {/if}
      {#if music}
        <AddedSection
          albums={data.recently_added}
          {newAlbums}
          canScan={!!me.data?.permissions.includes('start_scan')}
        />
      {/if}
      {#if books}
        <PageState error={shelf.isError} onretry={() => shelf.refetch()}>
          {#if shelf.data?.length}
            <BooksSection books={shelf.data} />
          {/if}
        </PageState>
      {/if}
      {#if music}
        <PlaylistsSection playlists={data.playlists} mixes={mixes.data} canCreate={contribute} />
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

  /* The shell reserves space after the status area even when it contains only whitespace. */
  :global(.banners:not(:has(*))) + header {
    margin-top: calc(-1 * var(--space-6));
  }
  @media (min-width: 801px) {
    :global(.banners:not(:has(*))) + header {
      margin-top: calc(-1 * var(--space-8));
    }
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
    letter-spacing: -0.03em;
    overflow-wrap: anywhere;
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
    container: home / inline-size;
    display: flex;
    flex-direction: column;
    gap: var(--space-10);
  }

  .hero {
    display: grid;
    grid-template-columns: minmax(0, 8fr) minmax(0, 4fr);
    gap: 20px;
  }
  .hero.single {
    grid-template-columns: minmax(0, 1fr);
  }
  .col {
    display: flex;
    flex-direction: column;
    gap: 20px;
    min-width: 0;
  }
  .col > :global(.tile:last-child) {
    flex: 1 0 auto;
  }
  @container home (max-width: 900px) {
    .hero {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
