<script lang="ts">
  import { formatNumber } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import {
    continentName,
    countryName,
    samePlace,
    total,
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
    room,
    zoom,
    type Framed
  } from './geo';
  import { LABEL_HEIGHT, labelWidth, readable } from './labels';
  import MapControls from './MapControls.svelte';
  import { untrack, type Snippet } from 'svelte';

  /**
   * The map of the radio: the choices of the next level of the spot (continents, the countries of one,
   * the places of one), each a button with its stations. Buttons zoom and move it (MapControls), a drag
   * too; the wheel and the trackpad scroll the page. The place bar (PlaceBar) makes the same choices.
   * Labels that would cover a label of more stations wait for a closer zoom, where they may stand next
   * to their point.
   */
  let {
    overview,
    /** The places of the country chosen, none while they load. */
    places,
    spot = $bindable(),
    corner
  }: { overview: Overview; places?: Place[]; spot: Spot; corner?: Snippet } = $props();

  let view = $state(WORLD);
  /** The view of the spot, where zooming out ends before it goes up a level. */
  let framed = WORLD;
  /** The box of the drawing, in the middle of a map that may be wider. */
  let box = $state<HTMLElement>();
  let boxWidth = $state(0);
  let boxHeight = $state(0);
  let mapWidth = $state(0);
  /** The map on each side of the box, in percent of the box. */
  const side = $derived(boxWidth ? Math.max(mapWidth / boxWidth - 1, 0) * 50 : 0);

  type Point = [number, number];
  type Choice = { name: string; stations: number; at: Point | null; to: Spot; chosen: boolean };
  type Located = { lat?: number | null; long?: number | null };
  const point = (p: Located) => (p.lat != null && p.long != null ? project(p.long, p.lat) : null);
  const points = (list: Located[]) => list.map(point).filter((p) => p !== null);

  const countries = $derived(
    overview.continents.find((c) => c.code === spot.continent)?.countries ?? []
  );
  const choices: Choice[] = $derived.by(() => {
    const { continent, country } = spot;
    if (!continent)
      return overview.continents.map((c) => ({
        name: continentName(c.code),
        stations: c.stations,
        at: CONTINENTS[c.code] ? project(...CONTINENTS[c.code]) : null,
        to: { continent: c.code },
        chosen: false
      }));
    if (!country)
      return countries.map((c) => ({
        name: countryName(c.countrycode),
        stations: c.stations,
        at: point(c),
        to: { continent, country: c.countrycode },
        chosen: false
      }));
    return (places ?? []).map((p) => ({
      name: p.place!,
      stations: p.stations,
      at: point(p),
      to: { continent, country, place: p },
      chosen: samePlace(p, spot.place)
    }));
  });

  // The markers that show, in px of the box for their labels.
  const marks = $derived(
    readable(
      choices.flatMap((c) => {
        const pos = c.at && place(c.at, view, side);
        if (!pos) return [];
        const count = formatNumber(c.stations);
        return [
          {
            ...c,
            pos,
            count,
            x: (pos.left / 100) * boxWidth,
            y: (pos.top / 100) * boxHeight,
            width: labelWidth(c.name, count),
            height: LABEL_HEIGHT,
            pinned: c.chosen
          }
        ];
      }),
      // A continent has no point of its own: a row away it still stands on its land. A place is the
      // mean of its stations in a cell of 1 degree: half of it is within its accuracy.
      spot.continent ? degree(view.k, boxWidth) / 2 : LABEL_HEIGHT + 5
    )
  );

  // A continent frames its countries, a country its places, a city comes to the middle.
  $effect(() => {
    // The view waits for the places, to move once.
    if (spot.country && !places) return;
    // The width now, not on each resize: that would undo the zoom and the moves of the user.
    const width = untrack(() => boxWidth);
    const own = (places ?? []).flatMap((p): Framed[] => {
      const at = point(p);
      return at ? [[...at, room(labelWidth(p.place!, formatNumber(p.stations)), width)]] : [];
    });
    framed = focus(
      points(countries),
      own.length ? own : points(countries.filter((c) => c.countrycode === spot.country)),
      (spot.place && point(spot.place)) ?? undefined,
      untrack(() => view.k)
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

  const STEP = 1.5;
  /** Zooms around the place chosen while it shows, or else around the middle. */
  function zoomBy(factor: number) {
    const { left, top } = marks.find((s) => s.pinned)?.pos ?? { left: 50, top: 50 };
    view = zoom(view, factor, (left / 100) * WIDTH, (top / 100) * HEIGHT);
  }
  const zoomIn = () => zoomBy(Math.min(STEP, closest(boxWidth) / view.k));
  // Back to the view of the spot, then up one level: place, country, continent, world.
  function zoomOut() {
    const times = view.k / framed.k;
    if (times > STEP * 1.001) zoomBy(1 / STEP);
    else if (times > 1.001) view = framed;
    else if (spot.place) spot = { continent: spot.continent, country: spot.country };
    else if (spot.country) spot = { continent: spot.continent };
    else spot = {};
  }
  const hint = $derived.by(() => {
    if (!spot.continent) return m.radio_hint_continent();
    if (!spot.country) return m.radio_hint_country();
    // No place left to choose.
    return spot.place || places?.length === 0 ? total(overview, spot) : m.radio_hint_place();
  });
</script>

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
      {#each marks as mark (mark.name)}
        {@const texts = { name: mark.name, count: mark.stations }}
        <button
          type="button"
          class="marker"
          class:selected={mark.chosen}
          aria-pressed={spot.country ? mark.chosen : undefined}
          style:left="{mark.pos.left}%"
          style:top="{(mark.y / boxHeight) * 100}%"
          aria-label={spot.country ? m.radio_marker_place(texts) : m.radio_marker_open(texts)}
          onclick={() => (spot = mark.to)}
        >
          {mark.name}
          <span class="count num">{mark.count}</span>
        </button>
      {/each}
    </div>
  </div>
  <div class="extras">
    <div class="corner">{@render corner?.()}</div>
    <p class="hint" aria-live="polite">{hint}</p>
  </div>
  <MapControls
    bind:view
    max={closest(boxWidth)}
    world={!spot.continent}
    onworld={() => {
      spot = {};
      view = WORLD;
    }}
    onzoomin={zoomIn}
    onzoomout={zoomOut}
  />
</section>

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

  /* Keep the shuffle button and hint clear of map markers on small screens. */
  @container (max-width: 640px) {
    .extras {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      justify-content: space-between;
      gap: var(--space-2);
      padding: var(--space-2);
      background: var(--white-04);
    }

    .corner,
    .hint {
      position: static;
    }
  }
</style>
