<script lang="ts">
  import { page } from '$app/state';
  import { Tabs } from 'bits-ui';
  import { tick } from 'svelte';
  import { ApiError } from '../../api';
  import { formatNumber } from '../../i18n/format';
  import { m } from '../../paraglide/messages';
  import Section from '../../profile/Section.svelte';
  import { meQuery } from '../../shell/session';
  import ReportPages from '../health/ReportPages.svelte';
  import { settingsQuery, type ServerAdminInfo } from '../settings';
  import type { AccessChecks } from './access.svelte';
  import AlbumDecision from './AlbumDecision.svelte';
  import EditionDecision from './EditionDecision.svelte';
  import IssueRow from './IssueRow.svelte';
  import { decision, fullTitle } from './issueText';
  import {
    issueCounts,
    issueScope,
    pageOfIssues,
    pageSize,
    refreshIssues,
    updateIssue,
    type IssueState,
    type SyncIssue
  } from './issues';

  let { access, server }: { access: AccessChecks; server: ServerAdminInfo } = $props();
  const me = meQuery();
  const counts = issueCounts(() => me.data);
  const settings = settingsQuery(() => me.data?.role === 'admin');
  const tabs = $derived({
    open: m.sync_tab_open(),
    ignored: m.sync_tab_ignored(),
    resolved: m.sync_tab_resolved()
  });
  const empty = $derived({
    open: m.sync_empty(),
    ignored: m.sync_ignored_empty(),
    resolved: m.sync_resolved_empty()
  });
  const states = ['open', 'ignored', 'resolved'] as const;
  let selected = $state<IssueState>('open');
  let dialog = $state.raw<SyncIssue>();
  let busy = $state(false);
  let error = $state('');
  let checked = $state<number>();
  let panel = $state<HTMLDivElement>();
  let next: number | undefined;
  let trigger: HTMLElement | null = null;

  $effect(() => {
    const target = panel;
    if (!target || page.url.hash !== '#sync-problems') return;
    const frame = requestAnimationFrame(() => {
      target.focus();
      target.scrollIntoView();
    });
    return () => cancelAnimationFrame(frame);
  });

  function tab() {
    return panel?.querySelector<HTMLElement>('[role="tab"][aria-selected="true"]') ?? null;
  }

  function select(state: string) {
    selected = states.find((name) => name === state) ?? 'open';
    error = '';
    checked = undefined;
  }

  async function close() {
    dialog = undefined;
    await tick();
    (trigger?.isConnected ? trigger : tab())?.focus();
  }

  async function refresh(item: SyncIssue) {
    const state = selected;
    await refreshIssues();
    await tick();
    if (state !== selected) return;
    const row = (id?: number) => panel?.querySelector<HTMLElement>('[data-issue="' + id + '"]');
    (row(item.id) ?? row(next) ?? tab())?.focus();
  }

  async function resolved(item: SyncIssue) {
    dialog = undefined;
    void access.read();
    await refresh(item);
  }

  async function act(items: SyncIssue[], i: number, ignore: boolean) {
    if (busy) return;
    const item = items[i];
    const check = access[item.library];
    error = '';
    checked = undefined;
    next = (items[i + 1] ?? items[i - 1])?.id;
    if (!ignore && decision(item) !== 'recheck') {
      trigger = panel?.querySelector<HTMLElement>('[data-issue="' + item.id + '"] button') ?? null;
      dialog = item;
      return;
    }
    busy = true;
    try {
      if (ignore) await updateIssue(item.id, 'ignore');
      else {
        await check.check('recheck');
        if (check.failed) error = m.sync_recheck_failed();
        else {
          if (
            item.work_id != null &&
            ['invalid', 'future', 'unreadable', 'ambiguous'].includes(item.kind)
          )
            await updateIssue(item.id, 'refresh');
          checked = item.id;
        }
      }
    } catch (e) {
      if (!(e instanceof ApiError && e.status === 409)) error = m.sync_action_failed();
    } finally {
      busy = false;
      await refresh(item);
    }
  }
</script>

<div id="sync-problems" tabindex="-1" bind:this={panel}>
  <Tabs.Root value={selected} onValueChange={select}>
    <Section title={m.sync_title()} icon="alert">
      {#snippet tools()}
        <Tabs.List class="tabs-list" aria-label={m.sync_title()}>
          {#each states as state (state)}
            <Tabs.Trigger value={state} class="tabs-trigger">
              {tabs[state]} · {formatNumber(counts.data?.[state] ?? 0)}
            </Tabs.Trigger>
          {/each}
        </Tabs.List>
      {/snippet}
      <div class="explanation">
        <p>{m.sync_intro()}</p>
        <p>{m.sync_ignore_note()}</p>
      </div>
      {#if error}<p role="alert">{error}</p>{/if}
      {#each states as state (state)}
        <Tabs.Content value={state}>
          {#if selected === state && me.data?.role === 'admin'}
            <ReportPages
              report="issues"
              group={issueScope(me.data) + '/' + state}
              limit={pageSize}
              load={(cursor, signal) => pageOfIssues(state, cursor, signal)}
              totalLabel={() => tabs[state]}
            >
              {#snippet children(data)}
                {#if data.items.length}
                  <ul>
                    {#each data.items as item, i (item.id)}
                      <IssueRow
                        {item}
                        {state}
                        {access}
                        {server}
                        local={settings.data?.storage[item.library].metadata === 'data'}
                        disabled={busy}
                        checked={checked === item.id}
                        onact={() => act(data.items, i, false)}
                        onignore={() => act(data.items, i, true)}
                        fallbackFocus={tab}
                      />
                    {/each}
                  </ul>
                {:else}
                  <div class="empty" role="status">
                    <strong>{empty[state]}</strong>
                    {#if state === 'open'}<p>{m.sync_empty_hint()}</p>{/if}
                  </div>
                {/if}
              {/snippet}
            </ReportPages>
          {/if}
        </Tabs.Content>
      {/each}
    </Section>
  </Tabs.Root>
</div>

{#if dialog}
  {@const item = dialog}
  {#if decision(item) === 'edition'}
    <EditionDecision {item} onclose={close} onresolved={() => resolved(item)} />
  {:else if item.work_id != null}
    <AlbumDecision
      albumId={item.work_id}
      book={item.library === 'audiobooks'}
      title={fullTitle(item)}
      onclose={close}
      onresolved={() => resolved(item)}
    />
  {/if}
{/if}

<style>
  #sync-problems {
    min-width: 0;
    overflow-wrap: anywhere;
    scroll-margin-top: calc(var(--topbar-height) + 12px);
  }
  #sync-problems :global(.tabs-list) {
    flex-wrap: wrap;
    border-radius: var(--radius-3xl);
  }
  #sync-problems :global(.tabs-trigger) {
    padding: 0 12px;
  }
  .explanation {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(400px, 100%), 1fr));
    gap: 10px 40px;
  }
  .empty {
    padding: 16px 0;
    border-top: 1px solid var(--white-12);
  }
  p,
  ul {
    margin: 0;
    padding: 0;
  }
  ul {
    list-style: none;
  }
  p {
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }
  p[role='alert'] {
    color: var(--danger-text);
  }
</style>
