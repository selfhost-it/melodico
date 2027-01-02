<script lang="ts">
  import Button from '../../components/Button.svelte';
  import { formatDayTime } from '../../i18n/format';
  import { m } from '../../paraglide/messages';
  import type { ServerAdminInfo } from '../settings';
  import AccessGuide from './AccessGuide.svelte';
  import type { AccessChecks } from './access.svelte';
  import { describe, decision, sharedArtist, titleOf } from './issueText';
  import type { IssueState, SyncIssue } from './issues';
  import { probeTime } from './status';

  let {
    item,
    state,
    local,
    access,
    server,
    disabled,
    onact,
    onignore,
    fallbackFocus,
    checked
  }: {
    item: SyncIssue;
    state: IssueState;
    local: boolean;
    access: AccessChecks;
    server: ServerAdminInfo;
    disabled: boolean;
    onact: () => void;
    onignore: () => void;
    fallbackFocus: () => HTMLElement | null;
    checked: boolean;
  } = $props();
  const title = $derived(titleOf(item));
  const check = $derived(access[item.library]);
  const problem = $derived(describe(item, local));
  const action = $derived(decision(item));
  const testing = $derived(check.testing && action === 'recheck');
  const label = $derived(
    action === 'recordings'
      ? m.recordings_open()
      : action === 'edition'
        ? m.sync_edition_open()
        : action === 'album'
          ? item.kind === 'missing'
            ? m.sync_choose()
            : m.sync_compare()
          : testing
            ? m.storage_recheck_running()
            : m.storage_recheck()
  );
  const probe = $derived(check.report?.last_probe);
  const when = (seconds: number) => formatDayTime(new Date(seconds * 1000));
</script>

<li tabindex="-1" data-issue={item.id}>
  <div>
    <strong><bdi>{title}</bdi></strong>
    <p>
      {#if sharedArtist(item)}<bdi>{item.folder}</bdi>
      {:else if item.kind === 'artist_profile'}{m.sync_artist_profiles_in_albums()}
      {:else if item.work_id == null}{m.sync_kind_library()}
      {:else if item.library === 'music'}{item.creator
          ? m.sync_kind_album({ artist: item.creator })
          : m.page_album()}
      {:else}{item.creator ? m.sync_kind_book({ author: item.creator }) : m.page_audiobook()}{/if}
    </p>
  </div>
  <div>
    <strong>{problem.heading}</strong>
    {#if state === 'resolved'}
      <small>{m.sync_resolved_at({ when: when(item.resolved_at ?? item.detected_at) })}</small>
    {:else}
      <p class="details">{problem.text}</p>
      <small>
        {m.sync_found({ when: when(item.detected_at) })}
        {#if problem.location}
          · {problem.location}{/if}
      </small>
      {#if state === 'ignored'}
        <small>{m.sync_ignored_at({ when: when(item.ignored_at ?? item.detected_at) })}</small>
      {/if}
      {#if checked}
        <small role="status">
          {item.kind === 'access' && probe?.writable
            ? m.sync_still_pending({ when: probeTime(probe) })
            : m.sync_checked()}
        </small>
      {/if}
    {/if}
  </div>
  {#if state !== 'resolved'}
    <div class="actions">
      <Button label={label + ' · ' + title} disabled={disabled || testing} onclick={onact}>
        {label}
      </Button>
      {#if item.kind === 'root' && item.reason !== 'out_of_space'}
        <AccessGuide {access} {server} library={item.library} {fallbackFocus} />
      {/if}
      {#if state === 'open'}
        <Button
          variant="ghost"
          label={m.sync_ignore_label({ title })}
          {disabled}
          onclick={onignore}
        >
          {m.sync_ignore()}
        </Button>
      {/if}
    </div>
  {/if}
</li>

<style>
  li {
    display: grid;
    grid-template-columns: minmax(0, 15rem) minmax(13rem, 1fr) auto;
    gap: 12px 20px;
    align-items: start;
    padding: 16px 0;
    border-top: 1px solid var(--white-12);
    overflow-wrap: anywhere;
  }
  strong {
    display: block;
    font-weight: 600;
  }
  p,
  small {
    display: block;
    margin: 3px 0 0;
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }
  small {
    font-size: var(--font-size-sm);
  }
  .details {
    color: var(--text-2);
  }
  .actions {
    display: flex;
    gap: 8px;
    align-items: center;
    justify-content: flex-end;
    flex-wrap: wrap;
  }
  .actions :global(.btn) {
    white-space: normal;
    max-width: 100%;
  }
  @media (max-width: 1150px) {
    li {
      grid-template-columns: minmax(0, 12rem) minmax(0, 1fr);
    }
    .actions {
      grid-column: 2;
      justify-content: flex-start;
    }
  }
  @media (max-width: 700px) {
    li {
      display: flex;
      flex-direction: column;
      align-items: stretch;
    }
  }
</style>
