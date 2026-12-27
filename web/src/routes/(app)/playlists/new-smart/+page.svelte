<script lang="ts">
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { page } from '$app/state';
  import { can } from '../../../../lib/actions/actions';
  import Button from '../../../../lib/components/Button.svelte';
  import EmptyState from '../../../../lib/components/EmptyState.svelte';
  import { m } from '../../../../lib/paraglide/messages';
  import Page from '../../../../lib/shell/Page.svelte';
  import { meQuery } from '../../../../lib/shell/session';
  import SmartEditor from '../../../../lib/smart/SmartEditor.svelte';
  import { smartDraft } from '../../../../lib/tracks/draft';
  import { readState, writeState } from '../../../../lib/tracks/state';

  const me = meQuery();
  const address = $derived(readState(page.url.searchParams));
  const draft = $derived(smartDraft(address.filters, address.sorting));

  const notes = $derived.by(() => {
    const {
      filters: { quality, decade },
      sorting
    } = address;
    const parts = [m.smart_order_hint()];
    if (quality === 'lossless') parts.push(m.tracks_smart_lossless());
    if (decade !== null && decade + 9 >= new Date().getFullYear())
      parts.push(m.tracks_smart_since({ year: decade }));
    if (draft.kind === 'ready' && draft.fallback) parts.push(m.tracks_smart_fallback());
    else if (sorting.order === 'desc') parts.push(m.tracks_smart_ties());
    return parts.join(' ');
  });

  function back() {
    // eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved, with its query
    void goto(resolve('/(app)/tracks') + writeState(address));
  }
</script>

{#if !can(me.data).contribute}
  <Page title={m.page_playlist_new_smart()}>
    <EmptyState icon="smart" title={m.api_forbidden_listener()} />
  </Page>
{:else if address.invalid || draft.kind === 'invalid' || draft.kind === 'disabled'}
  <Page title={m.page_playlist_new_smart()}>
    <EmptyState
      icon="smart"
      title={draft.kind === 'disabled' ? m.tracks_smart_disabled() : m.tracks_smart_invalid()}
    >
      {#snippet action()}<Button onclick={back}>{m.nav_tracks()}</Button>{/snippet}
    </EmptyState>
  </Page>
{:else if draft.kind === 'ready'}
  {#key page.url.search}
    <SmartEditor initial={draft.smart} oncancel={back}>
      {#snippet describe()}
        <p class="notice">{notes}</p>
      {/snippet}
    </SmartEditor>
  {/key}
{:else}
  <SmartEditor />
{/if}

<style>
  .notice {
    margin: 0;
    padding: var(--space-3) var(--space-4);
    border-radius: var(--radius-lg);
    color: var(--text-2);
    background: var(--white-05);
  }
</style>
