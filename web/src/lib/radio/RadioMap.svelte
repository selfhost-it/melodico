<script lang="ts">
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
    closest,
    degree,
    focus,
    land,
    place,
    project,
    zoom
  } from './geo';
  import { LABEL_HEIGHT, labelWidth, readable } from './labels';
  import MapControls from './MapControls.svelte';
  import MapPath from './MapPath.svelte';
  import { untrack, type Snippet } from 'svelte';

  /**
   * The map of the radio: the continents, then the places of one,
   * each a button with its stations. Buttons zoom and move it (MapControls), a drag too; the wheel and
   * the trackpad scroll the page. The list below (PlaceList) opens the same places. Labels that would
   * cover a label of more stations wait for a closer zoom, where they may stand next to their point.
   */
  let {
    overview,
    places,
    spot = $bindable(),
    corner
  }: { overview: Overview; places?: Place[]; spot: Spot; corner?: Snippet } = $props();

  let view = $state(WORLD);
  /** The view of the step of the path, where zooming out ends before it goes up a step. */
  let framed = WORLD;
  /** The box of the drawing, in the middle of a map that may be wider. */
  let box = $state<HTMLElement>();
  let boxWidth = $state(0);
  let boxHeight = $state(0);
  let mapWidth = $state(0);
  /** The map on each side of the box, in percent of the box. */
  const side = $derived(boxWidth ? Math.max(mapWidth / boxWidth - 1, 0) * 50 : 0);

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

  // The markers that show, in px of the box for their labels.
  const marks = $derived(
    readable(
      spots.flatMap((s) => {
        const at = place(s.at, view, side);
        if (!at) return [];
        const count = formatNumber(s.place.stations);
        return [
          {
            ...s,
            pos: at,
            count,
            x: (at.left / 100) * boxWidth,
            y: (at.top / 100) * boxHeight,
            width: labelWidth(shortName(s.place), count),
            height: LABEL_HEIGHT,
            stations: s.place.stations,
            pinned: samePlace(s.place, spot.place)
          }
        ];
      }),
      // A place is the mean of its stations in a cell of 1 degree: half of it is within its accuracy.
      degree(view.k, boxWidth) / 2
    )
  );

  // A new continent frames its places, a country its own, a city comes to the middle.
  $effect(() => {
    const p = spot.place;
    const chosen = p && spots.find((s) => samePlace(s.place, p));
    const pick = !p
      ? undefined
      : p.place == null
        ? { country: spots.filter((s) => s.place.countrycode === p.countrycode).map((s) => s.at) }
        : chosen
          ? { city: chosen.at, k: untrack(() => view.k) }
          : undefined;
    framed = focus(
      spots.map((s) => s.at),
      pick
    );
    view = framed;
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
  const STEP = 1.5;
  /** Zooms around the place chosen while it shows, or else around the middle. */
  function zoomBy(factor: number) {
    const { left, top } = marks.find((s) => s.pinned)?.pos ?? { left: 50, top: 50 };
    view = zoom(view, factor, (left / 100) * WIDTH, (top / 100) * HEIGHT);
  }
  const zoomIn = () => zoomBy(Math.min(STEP, closest(boxWidth) / view.k));
  // Back to the view of the step of the path, then up one step: place, continent, world.
  function zoomOut() {
    const times = view.k / framed.k;
    if (times > STEP * 1.001) zoomBy(1 / STEP);
    else if (times > 1.001) view = framed;
    else if (spot.place) open(spot.continent!);
    else world();
  }
  const shortName = (p: Place) => p.place ?? placeName(p);
  const hint = $derived(
    spot.place
      ? m.radio_hint_stations({ count: spot.place.stations })
      : spot.continent
        ? m.radio_hint_place()
        : m.radio_hint_continent()
  );
</script>

<MapPath bind:spot />

<section class="map" aria-label={m.radio_map()} aria-describedby="radio-map-keys">
  <div class="view" bind:clientWidth={mapWidth}>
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

    <div class="drawing" bind:this={box} bind:clientWidth={boxWidth} bind:clientHeight={boxHeight}>
      {#if !spot.continent}
        {#each continents as c (c.code)}
          {@const at = place(c.at, view, side)}
          {#if at}
            <button
              type="button"
              class="marker"
              style:left="{at.left}%"
              style:top="{at.top}%"
              aria-label={m.radio_marker_continent({
                name: continentName(c.code),
                count: c.stations
              })}
              onclick={() => open(c.code)}
            >
              {continentName(c.code)}
              <span class="count num">{formatNumber(c.stations)}</span>
            </button>
          {/if}
        {/each}
      {:else}
        {#each marks as s (s.place.countrycode + (s.place.place ?? ''))}
          <button
            type="button"
            class="marker city"
            class:selected={s.pinned}
            aria-pressed={s.pinned}
            style:left="{s.pos.left}%"
            style:top="{(s.y / boxHeight) * 100}%"
            aria-label={m.radio_marker_place({ name: shortName(s.place), count: s.place.stations })}
            onclick={() => pick(s.place)}
          >
            {shortName(s.place)}
            <span class="count num">{s.count}</span>
          </button>
        {/each}
      {/if}
    </div>
    <div class="corner">{@render corner?.()}</div>
    <p class="hint" aria-live="polite">{hint}</p>
  </div>
  <MapControls
    bind:view
    max={closest(boxWidth)}
    world={!spot.continent}
    onworld={() => {
      world();
      view = WORLD;
    }}
    onzoomin={zoomIn}
    onzoomout={zoomOut}
  />
</section>
<p id="radio-map-keys" class="keys">{m.radio_map_keys()}</p>

<style>
  .map {
    position: relative;
    container-type: inline-size;
  }

  /* As wide as the page and no higher than 600 px: the drawing then stands in the middle. */
  .view {
    position: relative;
    box-sizing: border-box;
    /* Not auto: the ratio would narrow it along with the height. */
    width: 100%;
    aspect-ratio: 1000 / 470;
    max-height: 600px;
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
    /* A finger across the map drags it; up and down it scrolls the page. */
    touch-action: pan-y pinch-zoom;
  }

  .drawing {
    position: absolute;
    top: 0;
    left: 50%;
    height: 100%;
    aspect-ratio: 1000 / 470;
    transform: translateX(-50%);
    pointer-events: none;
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
    pointer-events: auto;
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

  .keys {
    margin: var(--space-3) 0 0;
    color: var(--text-muted);
    font-size: var(--font-size-sm);
  }
</style>
