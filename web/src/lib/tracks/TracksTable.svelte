<script lang="ts">
  import { can, menu } from '../actions/actions';
  import { shown } from '../actions/userdata.svelte';
  import type { components } from '../api/schema';
  import ContextMenu from '../components/ContextMenu.svelte';
  import { m } from '../paraglide/messages';
  import { appPlayer } from '../player/app';
  import { meQuery } from '../shell/session';
  import VirtualTable from '../virtual/VirtualTable.svelte';
  import ColumnsMenu from './ColumnsMenu.svelte';
  import { shownColumns, type Column, type Kind, type Sort, type Sorting } from './columns';
  import SelectBox from './SelectBox.svelte';
  import { all, click, range, type Selection } from './selection';
  import SortButton from './SortButton.svelte';
  import TrackCell from './TrackCell.svelte';

  type Track = components['schemas']['Track'];

  /**
   * The table of the Tracks page: cover and play, title and artist, the columns the user chose, and the
   * actions. Only the rows on screen render (VirtualTable); `onend` asks for more rows. A click on a row,
   * its checkbox or Shift+arrows change the selection. A right click, the Menu key or
   * Shift+F10 on a row opens its menu, the one of "Altre azioni"; on touch, a long press.
   */
  let {
    rows,
    chosen,
    sorting,
    selection,
    onsort,
    onselect,
    oncolumns,
    onend
  }: {
    rows: readonly Track[];
    chosen: readonly Column[];
    sorting: Sorting;
    selection: Selection;
    onsort: (sorting: Sorting) => void;
    onselect: (selection: Selection) => void;
    oncolumns: (columns: Column[]) => void;
    onend: () => void;
  } = $props();

  const me = meQuery();
  const player = appPlayer();
  const contribute = $derived(can(me.data).contribute);

  type Cell = {
    kind: Kind;
    label: string;
    width: string;
    numeric?: boolean;
    sort?: Sort;
    min?: number;
    rank?: number;
  };
  // The checkboxes never hide: on a touch screen they are the only way to select several tracks.
  const cells: Cell[] = $derived([
    { kind: 'select', label: m.tracks_col_select(), width: '36px' },
    { kind: 'play', label: m.tracks_col_play(), width: '40px' },
    { kind: 'title', label: m.tracks_col_title(), width: 'minmax(0, 1.2fr)', min: 120 },
    ...shownColumns(chosen, contribute).map((c) => ({ ...c, kind: c.key, label: c.label() })),
    { kind: 'actions', label: m.tracks_col_actions(), width: '96px' }
  ]);

  /** The header of a column sorted now: `aria-sort` (title and artist share theirs). */
  function ariaSort(cell: Cell) {
    const on =
      cell.kind === 'title'
        ? ['title', 'artist'].includes(sorting.sort)
        : cell.sort === sorting.sort;
    if (!on) return undefined;
    return sorting.order === 'asc' ? ('ascending' as const) : ('descending' as const);
  }
  const columns = $derived(cells.map((c) => ({ ...c, sort: ariaSort(c) })));

  // shortcut: the queue gets the 500 tracks from the one played; a longer queue only weighs on its sync.
  const QUEUE = 500;
  const playFrom = (track: Track) => {
    const at = rows.indexOf(track);
    player.play(rows.slice(at, at + QUEUE));
  };

  const rowClass = (track: Track) =>
    [
      selection.ids.has(track.id) && 'selected',
      shown('track', track.id, 'disabled', track.disabled) && 'off',
      player.queue.current?.id === track.id && 'current'
    ]
      .filter(Boolean)
      .join(' ');

  // Each page loaded changes `rows`: without a selection, nothing to count across them.
  const picked = $derived.by(() => {
    const { ids } = selection;
    return ids.size ? rows.reduce((n, track) => n + +ids.has(track.id), 0) : 0;
  });
  const allChecked = $derived(picked === 0 ? false : picked === rows.length ? true : 'mixed');

  const indexOf = (e: Event) =>
    Number((e.target as Element).closest('[data-index]')?.getAttribute('data-index') ?? NaN);

  // A click on a row outside its links and buttons: that row, Ctrl/⌘ to add or remove it, Shift for a range.
  function onclick(e: MouseEvent) {
    const index = indexOf(e);
    if (Number.isNaN(index) || (e.target as Element).closest('a, button')) return;
    onselect(click(selection, rows, index, { shift: e.shiftKey, keep: e.ctrlKey || e.metaKey }));
  }

  // One context menu for the table, not one per row: it acts on the row of the last right click.
  let target: Track | undefined = $state();
  const context = $derived(
    target ? menu({ kind: 'track', track: target }, me.data) : { items: [] }
  );

  // Runs before the menu opens (capture). Outside the rows, as on the header, the browser keeps its own.
  function oncontextmenu(e: MouseEvent) {
    const index = indexOf(e);
    if (Number.isNaN(index)) e.stopPropagation();
    else target = rows[index];
  }

  // A long press on touch opens the menu without a contextmenu event (Bits UI): pick its row at
  // the start of the touch instead; outside the rows the menu has no entries and stays closed.
  function onpointerdown(e: PointerEvent) {
    if (e.pointerType === 'mouse') return;
    const index = indexOf(e);
    target = Number.isNaN(index) ? undefined : rows[index];
  }

  // Shift+arrows: VirtualTable moves the focus, the selection follows from the anchor.
  function onkeydown(e: KeyboardEvent) {
    const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
    const from = indexOf(e);
    if (!e.shiftKey || !step || Number.isNaN(from)) return;
    const to = Math.max(0, Math.min(rows.length - 1, from + step));
    onselect(range(selection, rows, to, { from }));
  }
</script>

<!-- The checkboxes are the keyboard way to select; a click anywhere on a row is a shortcut. -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="tracks"
  {onclick}
  {onkeydown}
  oncontextmenucapture={oncontextmenu}
  onpointerdowncapture={onpointerdown}
>
  <ContextMenu {...context}>
    <VirtualTable {rows} {columns} label={m.nav_tracks()} {rowClass} {onend}>
      {#snippet header(i)}
        {@const cell = cells[i]}
        {#if cell.kind === 'select'}
          <SelectBox
            checked={allChecked}
            label={allChecked === true
              ? m.tracks_select_none()
              : m.tracks_select_all({ count: rows.length })}
            onclick={() => onselect(all(selection, rows))}
          />
        {:else if cell.kind === 'play'}
          <span class="visually-hidden">{cell.label}</span>
        {:else if cell.kind === 'title'}
          <span class="sorts">
            <SortButton sort="title" label={cell.label} {sorting} {onsort} />
            <span aria-hidden="true">/</span>
            <SortButton sort="artist" label={m.tracks_col_artist()} {sorting} {onsort} />
          </span>
        {:else if cell.kind === 'actions'}
          <span class="visually-hidden">{cell.label}</span>
          <ColumnsMenu {chosen} {contribute} onchange={oncolumns} />
        {:else if cell.sort}
          <SortButton sort={cell.sort} label={cell.label} {sorting} {onsort} />
        {/if}
      {/snippet}
      {#snippet cell(track, i, tabindex)}
        {#if cells[i].kind === 'select'}
          <SelectBox
            checked={selection.ids.has(track.id)}
            label={m.tracks_select({ title: track.title })}
            {tabindex}
            onclick={(e) =>
              onselect(
                click(selection, rows, rows.indexOf(track), { shift: e.shiftKey, keep: true })
              )}
          />
        {:else}
          <TrackCell
            {track}
            kind={cells[i].kind}
            {tabindex}
            me={me.data}
            onplay={() => playFrom(track)}
          />
        {/if}
      {/snippet}
    </VirtualTable>
  </ContextMenu>
</div>

<style>
  .tracks,
  .tracks :global(.context-area) {
    height: 100%;
  }

  /* A narrow title column puts the artist under the title, so both sorts stay on screen. */
  .sorts {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    column-gap: var(--space-1);
  }

  .tracks :global([role='columnheader']:last-child) {
    display: flex;
    justify-content: flex-end;
  }

  /* The Tracks page dims a disabled row to 40 %: muted text keeps the contrast of WCAG AA instead. */
  .tracks :global(.row.off > [role='cell']:not(:last-child)) {
    color: var(--text-muted);
    filter: grayscale(1);
  }

  .tracks :global(.row.off .cover) {
    opacity: 0.4;
  }

  /* Shift+click selects rows, not their text. */
  .tracks :global(.row) {
    user-select: none;
  }

  /* The Tracks page: the accent at 12 % behind a selected row. */
  .tracks :global(.row.selected) {
    background: color-mix(in srgb, var(--accent) 12%, transparent);
  }
</style>
