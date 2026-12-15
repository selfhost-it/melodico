<script lang="ts">
  import Button from '../components/Button.svelte';
  import { formatNumber } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import {
    continentName,
    placeName,
    samePlace,
    type Overview,
    type Place,
    type Spot
  } from './catalog';
  import {
    CONTINENTS,
    HEIGHT,
    WIDTH,
    WORLD,
    borders,
    frame,
    land,
    place,
    project,
    zoom
  } from './geo';
  import type { Snippet } from 'svelte';

  /**
   * The map of the radio: the continents, then the places of one,
   * each a button with its stations. Drag to pan, the wheel to zoom; the buttons and the list below
   * (PlaceList) do the same from the keyboard.
   */
  let {
    overview,
    places,
    spot = $bindable(),
    corner
  }: { overview: Overview; places?: Place[]; spot: Spot; corner?: Snippet } = $props();

  let view = $state(WORLD);
  let box = $state<HTMLElement>();

  const continents = $derived(
    overview.continents.flatMap((c) => {
      const at = CONTINENTS[c.code] && project(...CONTINENTS[c.code]);
      return at ? [{ ...c, at }] : [];
    })
  );
  const spots = $derived(
    spot.continent && places
      ? places.flatMap((p) => {
          const at = p.lat != null && p.long != null ? project(p.long, p.lat) : null;
          return at ? [{ place: p, at }] : [];
        })
      : []
  );

  // A new continent or place frames its markers.
  $effect(() => {
    const chosen = spot.place && spots.find((s) => samePlace(s.place, spot.place));
    view = chosen
      ? frame([chosen.at], 120)
      : spot.continent
        ? frame(spots.map((s) => s.at))
        : WORLD;
  });

  // The wheel zooms around the pointer; a passive listener could not keep the page still.
  $effect(() => {
    const el = box;
    if (!el) return;
    const wheel = (event: WheelEvent) => {
      event.preventDefault();
      const [cx, cy] = local(event);
      view = zoom(view, event.deltaY < 0 ? 1.25 : 0.8, cx, cy);
    };
    el.addEventListener('wheel', wheel, { passive: false });
    return () => el.removeEventListener('wheel', wheel);
  });

  /** The point of the drawing box under the pointer. */
  function local(event: MouseEvent): [number, number] {
    const rect = box!.getBoundingClientRect();
    return [
      ((event.clientX - rect.left) / rect.width) * WIDTH,
      ((event.clientY - rect.top) / rect.height) * HEIGHT
    ];
  }

  let drag: { from: [number, number]; view: typeof view } | null = null;
  function down(event: PointerEvent) {
    drag = { from: local(event), view };
    (event.currentTarget as Element).setPointerCapture(event.pointerId);
  }
  function move(event: PointerEvent) {
    if (!drag) return;
    const [x, y] = local(event);
    view = zoom(
      { ...drag.view, x: drag.view.x + x - drag.from[0], y: drag.view.y + y - drag.from[1] },
      1
    );
  }

  const world = () => (spot = {});
  const open = (continent: string) => (spot = { continent });
  const pick = (place: Place) => (spot = { continent: place.continent, place });
  const shortName = (p: Place) => p.place ?? placeName(p);
  const hint = $derived(
    spot.place
      ? m.radio_hint_stations({ count: spot.place.stations })
      : spot.continent
        ? m.radio_hint_place()
        : m.radio_hint_continent()
  );
</script>

<nav class="crumbs" aria-label={m.radio_crumbs()}>
  <ol>
    <li>
      {#if spot.continent}
        <button type="button" class="crumb" onclick={world}>{m.radio_world()}</button>
      {:else}<span aria-current="location">{m.radio_world()}</span>{/if}
    </li>
    {#if spot.continent}
      <li>
        {#if spot.place}
          <button type="button" class="crumb" onclick={() => open(spot.continent!)}>
            {continentName(spot.continent)}
          </button>
        {:else}<span aria-current="location">{continentName(spot.continent)}</span>{/if}
      </li>
    {/if}
    {#if spot.place}<li><span aria-current="location">{placeName(spot.place)}</span></li>{/if}
  </ol>
</nav>

<section class="map" aria-label={m.radio_map()} bind:this={box}>
  <svg
    viewBox="0 0 {WIDTH} {HEIGHT}"
    aria-hidden="true"
    onpointerdown={down}
    onpointermove={move}
    onpointerup={() => (drag = null)}
    onpointercancel={() => (drag = null)}
  >
    <g transform="translate({view.x} {view.y}) scale({view.k})">
      <path class="land" d={land} />
      <path class="borders" d={borders} />
    </g>
  </svg>

  {#if !spot.continent}
    {#each continents as c (c.code)}
      {@const at = place(c.at, view)}
      {#if at}
        <button
          type="button"
          class="marker"
          style:left="{at.left}%"
          style:top="{at.top}%"
          aria-label={m.radio_marker_continent({ name: continentName(c.code), count: c.stations })}
          onclick={() => open(c.code)}
        >
          {continentName(c.code)}
          <span class="count num">{formatNumber(c.stations)}</span>
        </button>
      {/if}
    {/each}
  {:else}
    {#each spots as s (s.place.countrycode + (s.place.place ?? ''))}
      {@const at = place(s.at, view)}
      {#if at}
        <button
          type="button"
          class="marker city"
          class:selected={samePlace(s.place, spot.place)}
          aria-pressed={samePlace(s.place, spot.place)}
          style:left="{at.left}%"
          style:top="{at.top}%"
          aria-label={m.radio_marker_place({ name: shortName(s.place), count: s.place.stations })}
          onclick={() => pick(s.place)}
        >
          {shortName(s.place)}
          <span class="count num">{formatNumber(s.place.stations)}</span>
        </button>
      {/if}
    {/each}
  {/if}

  <div class="tools">
    <Button
      variant="icon"
      icon="home"
      label={m.radio_world_view()}
      disabled={!spot.continent && view.k === 1}
      onclick={() => {
        world();
        view = WORLD;
      }}
    />
    <Button
      variant="icon"
      icon="minus"
      label={m.radio_zoom_out()}
      disabled={view.k === 1}
      onclick={() => (view = zoom(view, 0.5))}
    />
  </div>
  <div class="corner">{@render corner?.()}</div>
  <p class="hint" aria-live="polite">{hint}</p>
</section>

<style>
  .crumbs ol {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    margin: 0 0 var(--space-3);
    padding: 0;
    list-style: none;
    color: var(--text-muted);
  }

  .crumbs li + li::before {
    content: '/';
    margin-right: var(--space-2);
    color: var(--text-subtle);
  }

  .crumbs [aria-current] {
    color: var(--text);
    font-weight: 600;
  }

  .crumb {
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    cursor: pointer;
  }

  .crumb:hover {
    color: var(--text);
    text-decoration: underline;
    text-underline-offset: 3px;
  }

  .map {
    position: relative;
    aspect-ratio: 1000 / 470;
    overflow: hidden;
    border: 1px solid var(--white-08);
    border-radius: var(--radius-xl);
    background: var(--white-04);
  }

  svg {
    display: block;
    width: 100%;
    height: 100%;
    cursor: grab;
    touch-action: none;
  }

  .land {
    fill: var(--white-08);
  }

  .borders {
    fill: none;
    stroke: var(--white-16);
    stroke-width: 0.6;
    vector-effect: non-scaling-stroke;
  }

  .marker {
    position: absolute;
    display: inline-flex;
    align-items: center;
    gap: var(--space-2);
    padding: 4px 10px 4px 4px;
    border: 1px solid var(--white-18);
    border-radius: var(--radius-full);
    background: var(--surface-menu);
    color: var(--text);
    font: inherit;
    font-size: var(--font-size-sm);
    font-weight: 600;
    white-space: nowrap;
    transform: translate(-50%, -50%);
    cursor: pointer;
    backdrop-filter: blur(6px);
  }

  .marker:hover {
    border-color: var(--text);
  }

  /* The count shows first, as in the design; the name reads first, as in the label. */
  .marker .count {
    order: -1;
    padding: 2px 8px;
    border-radius: var(--radius-full);
    background: var(--accent);
    color: var(--on-accent);
  }

  .marker.selected {
    box-shadow: 0 0 0 6px var(--white-08);
    border-color: var(--accent);
  }

  .tools {
    position: absolute;
    top: var(--space-3);
    right: var(--space-3);
    display: flex;
    gap: var(--space-2);
  }

  .tools :global(.btn) {
    background: var(--surface-menu);
  }

  .corner {
    position: absolute;
    bottom: var(--space-3);
    left: var(--space-3);
  }

  .hint {
    position: absolute;
    right: var(--space-3);
    bottom: var(--space-3);
    margin: 0;
    padding: 6px 12px;
    border-radius: var(--radius-full);
    background: var(--surface-menu);
    color: var(--text-2);
    font-size: var(--font-size-sm);
  }
</style>
