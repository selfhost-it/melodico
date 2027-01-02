<script lang="ts">
  import { afterNavigate, goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { page, updated } from '$app/state';
  import { Dialog } from 'bits-ui';
  import { onDestroy, untrack } from 'svelte';
  import { watchChanges } from '../../lib/actions/userdata.svelte';
  import { BookPreferences } from '../../lib/audiobooks/book-prefs';
  import { appBook } from '../../lib/audiobooks/player.svelte';
  import { toast } from '../../lib/components/toast.svelte';
  import Toaster from '../../lib/components/Toaster.svelte';
  import DeezerSearch from '../../lib/deezer/DeezerSearch.svelte';
  import AuthorMetadata from '../../lib/openlibrary/AuthorMetadata.svelte';
  import BookMetadata from '../../lib/openlibrary/BookMetadata.svelte';
  import { onSearchMetadata } from '../../lib/deezer/panel';
  import { m } from '../../lib/paraglide/messages';
  import Diagnostics from '../../lib/diagnostics/Diagnostics.svelte';
  import { diagnostics } from '../../lib/diagnostics/session.svelte';
  import Banners from '../../lib/shell/Banners.svelte';
  import { setLanguagePreference } from '../../lib/i18n/locale.svelte';
  import { applyAccent } from '../../lib/shell/accent';
  import { startPlayer } from '../../lib/player/app';
  import { setupPwa } from '../../lib/pwa/pwa';
  import { setRestoreJob, watchRestore } from '../../lib/settings/restore-session.svelte';
  import { listen, meQuery, prefsQuery, savePrefs, serverQuery } from '../../lib/shell/session';
  import { loadOpenGroups } from '../../lib/shell/nav';
  import Sidebar from '../../lib/shell/Sidebar.svelte';
  import { setTopBarHeight } from '../../lib/shell/topbar';
  import TopBar from '../../lib/shell/TopBar.svelte';
  import type { LayoutProps } from './$types';

  /** The shell of the signed-in pages: sidebar, top bar, banners and the page. */
  let { children }: LayoutProps = $props();

  const server = serverQuery();
  // Without a session the server info says so (`features` null), and a new server waits for its
  // setup: either opens its page at once, without asking for the user and getting a 401.
  const signedOut = $derived(server.data?.needs_setup === true || server.data?.features === null);
  $effect(() => {
    if (server.data?.needs_setup) void goto(resolve('/(auth)/setup'), { replaceState: true });
    else if (signedOut) {
      const next = encodeURIComponent(page.url.pathname + page.url.search);
      // The address carries the page to come back to, which resolve() cannot type (api/index.ts).
      // eslint-disable-next-line svelte/no-navigation-without-resolve
      void goto(`/login?next=${next}`);
    }
  });
  const me = meQuery(() => (server.isSuccess && !signedOut) || server.isError);
  const prefs = prefsQuery(() => me.isSuccess);
  const collapsed = $derived(prefs.data?.nav_collapsed ?? false);

  // The accent and the language of the user, at once on every page: a change in the profile shows
  // before the server has saved it (savePrefs).
  $effect(() => {
    if (prefs.data) applyAccent(prefs.data.accent);
  });
  $effect(() => {
    if (prefs.data) setLanguagePreference(prefs.data.language);
  });

  // The events flow while the page is on screen; a page leaving for the back-forward cache stops them.
  let shown = $state(true);
  const signedIn = $derived(me.isSuccess);
  $effect(() => {
    if (signedIn && shown) return listen();
  });
  $effect(() => {
    // The restored database can predate this session. Wait for sign-in to check the role.
    if (signedOut || !signedIn || !me.data) return;
    if (me.data.role !== 'admin') setRestoreJob(undefined);
    else if (shown) return watchRestore();
  });

  // The player of the app: one for every page, so the music goes on across them. Its queue
  // stays on the server for a user with the music library only.
  const music = $derived(me.data?.libraries.includes('music') ?? false);
  $effect(() => {
    if (signedIn) return startPlayer({ queue: music });
  });

  // The account can lose access while a file is still buffered.
  const reader = $derived(me.data?.libraries.includes('audiobooks') ? me.data.id : undefined);
  $effect(() => {
    const user = reader;
    const book = appBook();
    untrack(() => book.setAllowed(user !== undefined));
    if (user !== undefined) book.preferences = new BookPreferences(user, () => prefs.data);
  });

  onDestroy(() => appBook().setAllowed(false));

  // Installable only over HTTPS.
  $effect(() => {
    if (server.data) void setupPwa(server.data.secure_context);
  });

  // The desktop sidebar and the drawer share the choice, even with browser storage disabled.
  const userId = $derived(me.data?.id);
  $effect(() => {
    if (userId === undefined) return;
    const stop = watchChanges();
    return () => {
      diagnostics.discard();
      stop();
    };
  });
  let openGroups = $derived(userId === undefined ? undefined : loadOpenGroups(userId));
  let drawer = $state(false);
  $effect(() => {
    if (diagnostics.open) drawer = false;
  });
  let topbarHeight = $state(0);
  setTopBarHeight(() => topbarHeight);
  afterNavigate(() => (drawer = false));

  // SvelteKit polls for a new build (kit.version.pollInterval), and a new service worker asks at once
  // (lib/pwa/pwa.ts). "Aggiorna" loads it; else the next navigation does.
  $effect(() => {
    if (!updated.current) return;
    // Untracked: the toast list it changes must not run this effect again.
    untrack(() =>
      toast(m.update_available(), 0, { label: m.update_reload(), run: () => location.reload() })
    );
  });

  // "Metadati da Deezer" of the album that "Cerca metadati" in a menu names: one panel for every page.
  let deezerAlbum = $state(0);
  let deezer: DeezerSearch | undefined = $state();
  $effect(() =>
    onSearchMetadata((id, edition) => {
      deezerAlbum = id;
      deezer?.show(edition);
    })
  );

  // WebKit can leave the keyboard focus under a sticky heading even with scroll-margin-top.
  // Correct only an obscured control, after native focus scrolling and outside virtual lists.
  function revealFocus({ target }: FocusEvent) {
    if (!(target instanceof HTMLElement) || target.closest('.list-page, .scroller')) return;
    requestAnimationFrame(() => {
      if (!target.matches(':focus-visible')) return;
      const margin = parseFloat(getComputedStyle(target).scrollMarginTop);
      const top = target.getBoundingClientRect().top;
      if (margin > 0 && top < margin) window.scrollBy(0, top - margin);
    });
  }

  function skip(event: MouseEvent) {
    event.preventDefault();
    document.getElementById('main')?.focus();
  }
</script>

<svelte:window onpagehide={() => (shown = false)} onpageshow={() => (shown = true)} />

<a class="skip-link" href="#main" onclick={skip}>{m.skip_to_content()}</a>

{#if me.data && openGroups}
  <div class="shell">
    <div class="side">
      <Sidebar
        me={me.data}
        bind:open={openGroups}
        {collapsed}
        ontoggle={() => savePrefs({ nav_collapsed: !collapsed })}
      />
    </div>
    <Dialog.Root bind:open={drawer}>
      <Dialog.Portal>
        <Dialog.Overlay class="dialog-overlay" />
        <Dialog.Content class="drawer" aria-label={m.nav_label()}>
          <Sidebar me={me.data} bind:open={openGroups} />
        </Dialog.Content>
      </Dialog.Portal>
    </Dialog.Root>
    <div class="content" style:--topbar-height="{topbarHeight}px">
      <TopBar bind:height={topbarHeight} ondrawer={() => (drawer = true)} />
      <main id="main" tabindex="-1" onfocusin={revealFocus}>
        <Banners admin={me.data.role === 'admin'} />
        {@render children()}
      </main>
    </div>
  </div>
  <DeezerSearch albumId={deezerAlbum} button={false} bind:this={deezer} />
  <Diagnostics />
  <BookMetadata />
  <AuthorMetadata />
{/if}
<Toaster dismissLabel={m.close()} />

<style>
  .skip-link {
    position: fixed;
    z-index: 80;
    top: var(--space-2);
    left: var(--space-2);
    padding: var(--space-3) var(--space-4);
    border-radius: var(--radius-lg);
    background: var(--surface-menu);
    transform: translateY(-200%);
  }

  .skip-link:focus {
    transform: none;
  }

  .shell {
    display: flex;
    min-height: 100dvh;
  }

  .side {
    position: sticky;
    top: 0;
    flex: none;
    height: 100dvh;
  }

  .content {
    flex: 1;
    min-width: 0;
  }

  main {
    --title-height: 3.25rem;
    --covered: var(--topbar-height);
    padding: 40px 40px 56px;
    outline: none;
  }

  main:has(> :global(h1.pinned)) {
    /* Anchoring to the content below a shrinking two-line title can undo the scroll
       and repeatedly switch the title between its full and compact sizes. */
    overflow-anchor: none;
    --covered: calc(var(--topbar-height) + var(--title-height));
  }

  /* The pinned title already sits below the player. Giving it a margin would scroll the
     page on Back. ListPage and virtual rows manage focus in their own scroll areas. */
  main:not(:has(> :global(.list-page)))
    :global(:is(a, button, input, textarea, select, [tabindex]):not(.pinned, .scroller *)) {
    scroll-margin-top: calc(var(--covered) + var(--space-2));
  }

  :global(.drawer) {
    position: fixed;
    z-index: 41;
    inset: 0 auto 0 0;
  }

  @media (max-width: 800px) {
    .side {
      display: none;
    }

    main {
      padding: 24px 16px 48px;
    }
  }
</style>
