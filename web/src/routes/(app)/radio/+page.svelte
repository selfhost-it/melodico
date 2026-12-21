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
    current,
    overview,
    places,
    radioKey,
    samePlace,
    spotAt,
    spotOf,
    type Place,
    type Spot
  } from '../../../lib/radio/catalog';
  import CatalogUpdate from '../../../lib/radio/CatalogUpdate.svelte';
  import Favorites from '../../../lib/radio/Favorites.svelte';
  import FreshStations from '../../../lib/radio/FreshStations.svelte';
  import { appRadio } from '../../../lib/radio/listen.svelte';
  import { surprise } from '../../../lib/radio/mine';
  import PlaceBar from '../../../lib/radio/PlaceBar.svelte';
  import RadioMap from '../../../lib/radio/RadioMap.svelte';
  import SearchResults from '../../../lib/radio/SearchResults.svelte';
  import StationActions from '../../../lib/radio/StationActions.svelte';
  import Page from '../../../lib/shell/Page.svelte';
  import PageState from '../../../lib/shell/PageState.svelte';
  import { meQuery } from '../../../lib/shell/session';

  // The Radio page: the search, the favorites, and one card with the map of the catalog, the bar of the
  // place chosen and its stations. The map and the bar share `spot`, and read it as `now`.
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
    queryKey: [...radioKey, 'places', spot.country ?? null],
    queryFn: () => places(spot.country!),
    enabled: !!spot.country
  }));
  // The stations without a place belong to the country alone.
  const most = $derived((around.data ?? []).filter((p) => p.place));
  const listed = $derived(most.find((p) => samePlace(p, spot.place)));
  // The place chosen when it has fewer stations than those: the search and the player open any place.
  const beyond = createQuery(() => {
    const { country, place } = spot;
    return {
      queryKey: [...radioKey, 'places', country ?? null, place?.place ?? null],
      queryFn: () => places(country!, place!.place!),
      enabled: around.isSuccess && !!place && !listed
    };
  });
  // The place chosen with its stations of now: an update of the catalog can change or remove it.
  const chosen = $derived(listed ?? (beyond.data ? beyond.data[0] : spot.place));
  const here = $derived.by(() => {
    if (!spot.country || around.isPending) return undefined;
    return chosen && !listed ? [...most, chosen] : most;
  });
  const now = $derived(summary.data ? current(summary.data, spot, chosen) : spot);

  // The search waits for a pause in the typing.
  $effect(() => {
    const next = text.trim();
    const timer = setTimeout(() => (q = next), 250);
    return () => clearTimeout(timer);
  });

  function open(place: Place) {
    spot = spotOf(place);
    text = q = '';
  }

  /** Looks a place up, then opens it: a late answer gives way to a newer lookup and to a choice. */
  let lookup = 0;
  async function find(country: string, place?: string | null): Promise<boolean> {
    const [before, mine] = [spot, ++lookup];
    const found = await spotAt(country, place ?? undefined).catch(() => {});
    if (!found || spot !== before || lookup !== mine) return false;
    spot = found;
    return true;
  }

  // "Mostra sulla mappa" of the player links to a place here: `?country=IT&place=Roma`.
  let explore: HTMLElement | undefined = $state();
  let arriving = $state(false);
  async function follow(url: typeof page.url) {
    const country = url.searchParams.get('country');
    // The page without a place, from the sidebar: the link before it counts no more.
    if (!country) lookup++;
    else if (await find(country, url.searchParams.get('place'))) arriving = true;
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
    const { countrycode: country, name, place } = found.station;
    spot = found.continent ? { continent: found.continent, country } : {};
    radio.play(found.station);
    toast(m.radio_surprise_playing({ name }));
    if (place) await find(country, place);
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
    {#if q}<SearchResults {q} overview={summary.data} onplace={open} />{/if}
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
          <div class="card">
            <PlaceBar
              overview={summary.data}
              places={here}
              bind:spot={() => now, (next) => (spot = next)}
            />
            <RadioMap
              overview={summary.data}
              places={here}
              bind:spot={() => now, (next) => (spot = next)}
            >
              {#snippet corner()}
                <Button icon="shuffle" onclick={surprise_}>{m.radio_surprise()}</Button>
              {/snippet}
            </RadioMap>
            <FreshStations spot={now}>
              {#snippet actions(station, list)}<StationActions {station} {list} />{/snippet}
            </FreshStations>
          </div>
          <p id="radio-map-keys" class="keys">{m.radio_map_keys()}</p>
        </section>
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
    scroll-margin-top: calc(var(--covered) + var(--space-4));
  }

  .explore h2 {
    margin: 0;
    font-size: var(--font-size-h3);
  }

  .explore > p {
    margin: var(--space-1) 0 var(--space-4);
    color: var(--text-muted);
  }

  .card {
    overflow: hidden;
    border: 1px solid var(--white-08);
    border-radius: var(--radius-island);
    background: var(--surface-sidebar);
  }

  .explore > .keys {
    margin: var(--space-3) 0 0;
    font-size: var(--font-size-sm);
  }
</style>
