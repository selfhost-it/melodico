<script lang="ts">
  import { afterNavigate } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { page } from '$app/state';
  import { createQuery } from '@tanstack/svelte-query';
  import { onMount } from 'svelte';
  import Button from '../../../lib/components/Button.svelte';
  import EmptyState from '../../../lib/components/EmptyState.svelte';
  import SearchField from '../../../lib/components/SearchField.svelte';
  import { toast } from '../../../lib/components/toast.svelte';
  import { m } from '../../../lib/paraglide/messages';
  import {
    overview,
    placeAt,
    places,
    radioKey,
    samePlace,
    type Place,
    type Spot
  } from '../../../lib/radio/catalog';
  import CatalogUpdate from '../../../lib/radio/CatalogUpdate.svelte';
  import Favorites from '../../../lib/radio/Favorites.svelte';
  import FreshStations from '../../../lib/radio/FreshStations.svelte';
  import { appRadio } from '../../../lib/radio/listen.svelte';
  import { surprise } from '../../../lib/radio/mine';
  import PlaceList from '../../../lib/radio/PlaceList.svelte';
  import RadioMap from '../../../lib/radio/RadioMap.svelte';
  import SearchResults from '../../../lib/radio/SearchResults.svelte';
  import StationActions from '../../../lib/radio/StationActions.svelte';
  import Page from '../../../lib/shell/Page.svelte';
  import PageState from '../../../lib/shell/PageState.svelte';
  import { meQuery } from '../../../lib/shell/session';

  // The Radio page: the search, the favorites, the map of the catalog
  // and its stations.
  let spot = $state<Spot>({});
  let text = $state('');
  let q = $state('');
  const radio = appRadio();
  const me = meQuery();
  // A user without the radio library gets 403 on every request of the radio.
  const denied = $derived(me.data ? !me.data.libraries.includes('radio') : false);
  // "Aggiorna ora" of the catalog, next to its size or in its empty state.
  const admin = $derived(me.data?.role === 'admin');
  const summary = createQuery(() => ({
    queryKey: [...radioKey, 'overview'],
    queryFn: overview,
    enabled: !!me.data && !denied
  }));
  const around = createQuery(() => ({
    queryKey: [...radioKey, 'places', spot.continent ?? null],
    queryFn: () => places(spot.continent!),
    enabled: !!spot.continent
  }));
  // The places of the continent with the most stations, and the chosen one when it has fewer: the search
  // and the player open any place.
  const here = $derived.by(() => {
    const list = spot.continent ? around.data : undefined;
    const chosen = spot.place;
    return list && chosen && !list.some((p) => samePlace(p, chosen)) ? [...list, chosen] : list;
  });

  // The search waits for a pause in the typing.
  $effect(() => {
    const next = text.trim();
    const timer = setTimeout(() => (q = next), 250);
    return () => clearTimeout(timer);
  });

  function open(place: Place) {
    spot = { continent: place.continent, place };
    text = q = '';
  }

  // "Mostra sulla mappa" of the player links to a place here: `?country=IT&place=Roma`.
  let explore: HTMLElement | undefined = $state();
  let arriving = $state(false);
  async function follow(url: typeof page.url) {
    const country = url.searchParams.get('country');
    if (!country) return;
    const before = spot;
    const place = await placeAt(country, url.searchParams.get('place') ?? '').catch(() => {});
    // A late answer gives way to a newer link and to a choice made here meanwhile.
    if (!place || url.href !== page.url.href || spot !== before) return;
    open(place);
    arriving = true;
  }
  // On a reload or in a new tab the page mounts after the navigation, once the user is known.
  onMount(() => void follow(page.url));
  afterNavigate(({ from, to }) => {
    if (to && from?.url.pathname === to.url.pathname) void follow(to.url);
  });
  $effect(() => {
    if (!arriving || !explore) return;
    arriving = false;
    explore.scrollIntoView();
  });

  async function surprise_() {
    const found = await surprise();
    if (!found) return void toast(m.radio_surprise_none());
    spot = found.continent ? { continent: found.continent } : {};
    radio.play(found.station);
    toast(m.radio_surprise_playing({ name: found.station.name }));
  }
</script>

<Page title={m.nav_radio()}>
  {#if denied}
    <EmptyState
      icon="radio"
      title={m.radio_no_access_title()}
      description={m.radio_no_access_description()}
    >
      {#snippet action()}
        <a class="btn btn-primary" href={resolve('/(app)')}>{m.radio_no_access_home()}</a>
      {/snippet}
    </EmptyState>
  {:else}
    <div class="head">
      {#if summary.data}
        <div class="catalog">
          <p class="lede">
            {m.radio_summary({
              stations: m.radio_stations_web({ count: summary.data.stations }),
              countries: m.radio_countries({ count: summary.data.countries })
            })}
          </p>
          {#if admin && summary.data.stations > 0}<CatalogUpdate />{/if}
        </div>
      {/if}
      <div class="search">
        <SearchField
          label={m.radio_search()}
          placeholder={m.radio_search_placeholder()}
          bind:value={text}
        />
      </div>
    </div>
    {#if q}<SearchResults {q} onplace={open} />{/if}
    {#if me.data && me.data.role !== 'listener'}<Favorites />{/if}
    <PageState
      loading={summary.isPending}
      error={summary.isError}
      empty={summary.data?.stations === 0}
      onretry={() => summary.refetch()}
      emptyIcon="radio"
      emptyTitle={m.radio_empty_title()}
      emptyDescription={m.radio_empty_description()}
    >
      {#snippet emptyAction()}{#if admin}<CatalogUpdate />{/if}{/snippet}
      {#if summary.data}
        <section class="explore" bind:this={explore} aria-labelledby="radio-explore">
          <h2 id="radio-explore">{m.radio_explore_title()}</h2>
          <p>{m.radio_explore_description()}</p>
          <RadioMap overview={summary.data} places={here} bind:spot>
            {#snippet corner()}
              <Button icon="shuffle" onclick={surprise_}>{m.radio_surprise()}</Button>
            {/snippet}
          </RadioMap>
          <PlaceList overview={summary.data} places={here} bind:spot />
        </section>
        <FreshStations {spot}>
          {#snippet actions(station)}<StationActions {station} />{/snippet}
        </FreshStations>
      {/if}
    </PageState>
  {/if}
</Page>

<style>
  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-4);
    margin: calc(-1 * var(--space-4)) 0 var(--space-8);
  }

  .catalog {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-3) var(--space-4);
  }

  .lede {
    margin: 0;
    color: var(--text-muted);
  }

  .search {
    width: min(100%, 360px);
  }

  .explore {
    scroll-margin-top: var(--space-4);
  }

  .explore h2 {
    margin: 0;
    font-size: var(--font-size-h3);
  }

  .explore p {
    margin: var(--space-1) 0 var(--space-4);
    color: var(--text-muted);
  }
</style>
