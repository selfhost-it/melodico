<script lang="ts">
  import { formatNumber } from '../../i18n/format';
  import { m } from '../../paraglide/messages';
  import type { ServerAdminInfo } from '../settings';
  import { settingsHref, type LibraryRoot } from '../tabs';
  import type { AccessChecks } from './access.svelte';
  import AccessGuide from './AccessGuide.svelte';
  import CheckButton from './CheckButton.svelte';
  import ProbeResult from './ProbeResult.svelte';
  import { nameOf, preliminary, statusOf } from './status';

  let {
    access,
    server,
    library,
    usesFolder,
    active
  }: {
    access: AccessChecks;
    server: ServerAdminInfo;
    library: LibraryRoot;
    usesFolder: boolean;
    active: boolean;
  } = $props();
  const check = $derived(access[library]);
  const status = $derived(statusOf(check));
  const count = $derived(check.report?.affected_works ?? 0);
  const problem = $derived(
    ['missing', 'readonly', 'blocked', 'unreadable', 'partial'].includes(status)
  );
  const guide = $derived(problem || status === 'unknown');
  const saves = $derived(check.report?.saves);
  const retry = $derived(check.report?.retried);
  const hasProblems = $derived(!!(count || saves?.pending || saves?.conflicts));
  let action = $state<HTMLDivElement>();
</script>

<div>
  <!-- The drawer remains open when its own check restores access and hides the trigger. -->
  <div class="row wrap" class:hidden={!guide}>
    <span>
      {status === 'partial'
        ? m.storage_partial_hint()
        : status === 'unknown'
          ? m.storage_unknown_hint()
          : usesFolder
            ? m.storage_waiting()
            : m.storage_unused()}
    </span>
    <AccessGuide
      {access}
      {server}
      {library}
      fallbackFocus={() => (guide ? null : (action?.querySelector('button') ?? null))}
    />
  </div>
  <div class="row">
    <div>
      <strong>{m.storage_pre()}</strong>
      <p>{m.storage_pre_note()}</p>
    </div>
    <strong role="status">{preliminary(check)}</strong>
  </div>
  <div class="row" bind:this={action}>
    <div>
      <strong>{m.storage_test()}</strong>
      <p><ProbeResult {check} /></p>
      {#if retry}
        <p role="status">
          {retry.done || retry.pending || retry.conflicts
            ? m.storage_recheck_result({
                done: formatNumber(retry.done),
                denied: formatNumber(retry.pending),
                conflicts: formatNumber(retry.conflicts)
              })
            : m.storage_recheck_none()}
        </p>
      {/if}
    </div>
    <CheckButton {check} />
  </div>
  {#if count || (active && saves)}
    <div class="row">
      <div>
        <strong>{m.storage_saves()}</strong>
        {#if active && saves}
          <p role="status">
            {m.storage_saves_value({
              done: formatNumber(saves.done),
              pending: formatNumber(saves.pending),
              conflicts: formatNumber(saves.conflicts)
            })}
          </p>
        {/if}
        {#if count}
          <p role="status">
            {m.storage_errors({
              works: library === 'music' ? m.albums_count({ count }) : m.books_count({ count })
            })}
          </p>
          {#if usesFolder}<p>{m.storage_save_warning()}</p>{/if}
        {/if}
      </div>
      {#if hasProblems}
        <!-- eslint-disable svelte/no-navigation-without-resolve -- settingsHref resolves the section -->
        <a
          class="btn btn-secondary"
          aria-label={m.storage_details() + ' · ' + nameOf(library)}
          href={settingsHref('library') + '#sync-problems'}
        >
          {m.storage_details()}
        </a>
        <!-- eslint-enable svelte/no-navigation-without-resolve -->
      {/if}
    </div>
  {/if}
  {#if library === 'music'}
    <div class="row">
      <div id="storage-artist-files">
        <strong>{m.storage_artist_note()}</strong>
        <p>{m.storage_artist_shared()}</p>
        <p>{m.storage_artist_copy({ exportAll: m.export_all() })}</p>
      </div>
    </div>
  {/if}
</div>

<style>
  .row {
    display: flex;
    justify-content: space-between;
    align-items: center;
    box-sizing: border-box;
    min-height: 68px;
    padding-block: 10px;
    border-top: 1px solid var(--white-07);
    gap: 10px 16px;
  }
  .hidden {
    display: none;
  }
  .wrap {
    flex-wrap: wrap;
  }
  .wrap span {
    flex: 1 1 12rem;
  }
  strong {
    font-weight: 600;
  }
  strong[role='status'] {
    max-width: 48%;
    text-align: right;
  }
  p {
    margin: 2px 0 0;
    color: var(--text-subtle);
    font-size: var(--font-size-sm);
  }
  .row :global(.btn) {
    flex: none;
    white-space: normal;
    max-width: 100%;
    text-align: center;
  }
  @media (max-width: 360px) {
    .row {
      gap: 8px;
      flex-wrap: wrap;
    }
    .row > div {
      flex: 1 1 6rem;
    }
  }
</style>
