<script lang="ts">
  import Icon from '../components/Icon.svelte';
  import Select from '../components/Select.svelte';
  import { formatNumber } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import {
    continentName,
    countryName,
    total,
    within,
    type Overview,
    type Place,
    type Spot
  } from './catalog';

  /**
   * The place chosen, one selector per level: continent, country, place. Each lists the places of its
   * level with their stations, the most first, and choosing one clears the levels below. The total of
   * the place is the accessible name of the station list (FreshStations).
   */
  let {
    overview,
    places = [],
    spot = $bindable()
  }: { overview: Overview; places?: Place[]; spot: Spot } = $props();

  /** The value of "all", which no code and no place has. */
  const ALL = '*';
  type Level = {
    label: string;
    all: string;
    /** The choice, by value and by name: its entry can still be on its way. */
    value?: string;
    name?: string;
    items: { value: string; label: string; stations: number }[];
    /** Where the bar goes with a choice, or with "all". */
    to: (value?: string) => Spot;
  };
  const levels = $derived.by(() => {
    const { continent, country, place } = spot;
    const list: Level[] = [
      {
        label: m.radio_continent(),
        all: m.radio_all_continents(),
        value: continent,
        items: overview.continents.map((c) => ({
          value: c.code,
          label: continentName(c.code),
          stations: c.stations
        })),
        to: (value) => ({ continent: value })
      }
    ];
    if (continent) {
      const countries = overview.continents.find((c) => c.code === continent)?.countries ?? [];
      list.push({
        label: `${m.radio_country()} ${within(continentName(continent))}`,
        all: m.radio_all_countries(),
        value: country,
        items: countries.map((c) => ({
          value: c.countrycode,
          label: countryName(c.countrycode),
          stations: c.stations
        })),
        to: (value) => ({ continent, country: value })
      });
    }
    if (country) {
      list.push({
        label: `${m.radio_place()} ${within(countryName(country))}`,
        all: m.radio_all_places(),
        value: place?.place ?? undefined,
        name: place?.place ?? undefined,
        items: places.map((p) => ({ value: p.place!, label: p.place!, stations: p.stations })),
        to: (value) => ({ continent, country, place: places.find((p) => p.place === value) })
      });
    }
    return list;
  });
</script>

<div class="bar" role="group" aria-label={m.radio_bar()}>
  <span class="pin"><Icon name="pin" size={18} /></span>
  {#each levels as level, i (i)}
    <div class="level" class:chosen={level.value}>
      {#if i}<Icon name="chevron-right" size={14} />{/if}
      <Select
        label={level.label}
        menuLabel
        value={level.value ?? ALL}
        placeholder={level.name}
        items={[
          { value: ALL, label: level.all },
          ...level.items.map((item) => ({ ...item, count: formatNumber(item.stations) }))
        ]}
        onchange={(value) => (spot = level.to(value === ALL ? undefined : value))}
      />
    </div>
  {/each}
  <h3 id="radio-total" class="num">{total(overview, spot)}</h3>
</div>

<style>
  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2);
    padding: var(--space-3) var(--space-5);
    border-bottom: 1px solid var(--white-08);
    background: var(--surface-raised);
  }

  .pin {
    display: grid;
    color: var(--accent);
  }

  .level {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    min-width: 0;
    max-width: 100%;
    color: var(--text-subtle);
  }

  .level > :global(svg) {
    flex: none;
  }

  .level :global(.select) {
    min-width: 0;
    border-color: transparent;
    border-radius: var(--radius-xl);
    background: transparent;
    color: var(--text-muted);
    font-weight: 600;
  }

  .level :global(.select:hover) {
    background: var(--white-06);
  }

  .chosen :global(.select) {
    border-color: var(--white-12);
    background: var(--white-06);
    color: var(--text);
  }

  /* The name of a place can be longer than a phone is wide. */
  .level :global(.select > span:not(.visually-hidden)) {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  h3 {
    margin: 0 0 0 auto;
    color: var(--text-muted);
    font-family: inherit;
    font-size: var(--font-size-md);
    font-weight: 400;
    letter-spacing: normal;
  }
</style>
