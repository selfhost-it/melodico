<script lang="ts">
  import { onMount } from 'svelte';
  import { conflictKind } from './conflict';
  import { api } from '../api';
  import Cover from '../components/Cover.svelte';
  import Icon from '../components/Icon.svelte';
  import { formatClock } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import { coverOf, metaOf, type Found } from './deezer';
  import {
    choose,
    deltaOf,
    extrasOf,
    methodLabel,
    mappingOf,
    rowsOf,
    summaryOf,
    toCheck,
    type Choices,
    type Mapped,
    type Matching
  } from './matching';
  import ServiceOffline from '../components/ServiceOffline.svelte';
  import TrackPick from './TrackPick.svelte';

  /**
   * Step 3 of "Metadati da Deezer", "Abbina i brani": each file of the album
   * `albumId` with the track of the Deezer album `found` that the server matched, which the user can
   * change. `choices` holds the changes; `incomplete` tells whether a file is left to check or
   * without a track; `mapping` is what the import gets.
   */
  let {
    albumId,
    onblocked,
    onstale,
    revision,
    found,
    choices = $bindable({}),
    incomplete = $bindable(false),
    mapping = $bindable([])
  }: {
    albumId: number;
    onstale: () => void;
    revision: string;
    onblocked: (kind: string) => void;
    found: Found;
    choices?: Choices;
    incomplete?: boolean;
    mapping?: Mapped[];
  } = $props();

  let active = true;
  let matching: Matching | undefined = $state();
  let failed = $state(false);
  let busy = $state(false);
  let reset = $state<HTMLButtonElement>();

  async function load(deezerId: number) {
    busy = true;
    failed = false;
    try {
      const { data } = await api.POST('/api/albums/{id}/deezer/match', {
        params: { path: { id: albumId } },
        body: { deezer_album_id: deezerId }
      });
      if (!active) return;
      if (data && data.revision !== revision) return onstale();
      matching = data;
    } catch (e) {
      const kind = conflictKind(e);
      if (active && kind) onblocked(kind);
      matching = undefined;
      failed = true;
    } finally {
      busy = false;
    }
  }

  onMount(() => {
    void load(found.id);
    // The step replaces the control that had the focus.
    reset?.focus();
    return () => {
      active = false;
    };
  });

  const rows = $derived(matching ? rowsOf(matching, choices) : []);
  const summary = $derived(summaryOf(rows));
  const extras = $derived(matching ? extrasOf(matching, rows) : []);
  const usedBy = $derived(
    new Map(rows.flatMap((r) => (r.track ? [[r.track.id, r.file] as const] : [])))
  );
  $effect(() => {
    incomplete = !matching || summary.check + summary.none > 0;
    mapping = mappingOf(rows);
  });

  const summaryText = $derived(
    [
      m.deezer_match_matched({ matched: summary.matched, count: rows.length }),
      summary.check ? m.deezer_match_check({ count: summary.check }) : '',
      summary.none ? m.deezer_match_none({ count: summary.none }) : ''
    ]
      .filter((part) => !!part)
      .join(' · ')
  );

  function pick(file: number, track: number | null) {
    if (matching) choices = choose(matching, choices, file, track);
  }
</script>

<div class="match">
  <div class="head">
    <div class="album">
      <span class="cover"><Cover src={coverOf(found)} seed={found.title} /></span>
      <div>
        <p class="title">{found.title}</p>
        <p class="meta">{found.artist} · {metaOf(found)}</p>
      </div>
    </div>
    <div class="tools">
      <button
        type="button"
        class="btn btn-secondary"
        bind:this={reset}
        onclick={() => (choices = {})}
      >
        {m.deezer_match_reset()}
      </button>
    </div>
  </div>
  {#if failed}
    <ServiceOffline
      title={m.deezer_offline()}
      hint={m.deezer_offline_hint()}
      onretry={() => void load(found.id)}
    />
  {:else}
    <p class="summary" aria-live="polite">
      {#if matching}{summaryText}. {m.deezer_match_hint()}{:else}{m.deezer_matching()}{/if}
    </p>
    <table aria-busy={busy}>
      <caption class="visually-hidden">{m.deezer_match_table()}</caption>
      <thead>
        <tr>
          <th scope="col">{m.deezer_col_your_file()}</th>
          <th scope="col">{m.deezer_col_deezer_track()}</th>
          <th scope="col">{m.deezer_col_how()}</th>
        </tr>
      </thead>
      <tbody>
        {#each rows as row (row.file.track_id)}
          <tr class={{ check: toCheck(row), none: !row.track }}>
            <th scope="row">
              <code>{row.file.name}</code>
              <span class="num">{formatClock(row.file.duration)}</span>
            </th>
            <td>
              <TrackPick
                {row}
                tracks={matching?.tracks ?? []}
                {usedBy}
                onpick={(track) => pick(row.file.track_id, track)}
              />
            </td>
            <td>
              <span class="how">{methodLabel(row.method)}</span>
              {#if row.track}
                <span class="delta">{deltaOf(row.file.duration, row.track.duration)}</span>
              {/if}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
    {#if extras.length}
      <p class="extras">
        <Icon name="alert" size={16} />
        <span>
          {m.deezer_extras({ count: extras.length, titles: extras.map((t) => t.title).join(', ') })}
          {m.deezer_extras_note()}
        </span>
      </p>
    {/if}
  {/if}
</div>

<style>
  p {
    margin: 0;
  }

  .match {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .album {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .cover {
    flex: 0 0 44px;
    width: 44px;
    --radius-xl: 8px;
    --shadow-card: none;
  }

  .title {
    font-size: var(--font-size-base);
    font-weight: 700;
  }

  .meta {
    color: var(--text-muted);
    font-size: var(--font-size-xs);
  }

  .tools {
    display: flex;
    gap: 8px;
  }

  .summary {
    color: var(--text-2);
    font-size: var(--font-size-md);
  }

  table {
    width: 100%;
    border: 1px solid var(--white-08);
    border-radius: 14px;
    border-spacing: 0;
    table-layout: fixed;
    font-size: var(--font-size-md);
  }

  th,
  td {
    padding: 6px;
    text-align: left;
    vertical-align: middle;
  }

  th:first-child {
    padding-left: 14px;
  }

  th:last-child,
  td:last-child {
    width: 170px;
    padding-right: 14px;
  }

  thead th {
    height: 38px;
    background: var(--white-04);
    color: var(--text-subtle);
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: 0.14em;
    text-transform: uppercase;
  }

  thead th:nth-child(2) {
    width: 45%;
  }

  tbody tr > * {
    height: 52px;
    border-top: 1px solid var(--white-06);
  }

  tbody tr.check {
    background: rgba(242, 193, 78, 0.06);
  }

  tbody tr.none {
    background: var(--white-04);
  }

  tbody th {
    display: flex;
    flex-direction: column;
    justify-content: center;
    min-width: 0;
    font-weight: 400;
  }

  code {
    overflow: hidden;
    color: var(--text-2);
    font-size: var(--font-size-xs);
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  tbody th .num,
  .delta {
    color: var(--text-subtle);
    font-size: var(--font-size-xs);
  }

  td:last-child {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    justify-content: center;
    gap: 2px;
  }

  .how {
    padding: 2px 9px;
    border-radius: 999px;
    background: var(--accent);
    color: var(--on-accent);
    font-size: var(--font-size-xs);
    font-weight: 700;
  }

  .check .how {
    background: #f2c14e;
    color: var(--on-accent);
  }

  .none .how {
    background: var(--white-08);
    color: var(--text-2);
  }

  .extras {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }

  .extras :global(svg) {
    flex: none;
    margin-top: 1px;
    color: #f2c14e;
  }
</style>
