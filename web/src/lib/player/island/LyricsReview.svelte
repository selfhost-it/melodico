<script lang="ts">
  import { onDestroy } from 'svelte';
  import { api, ApiError, body, queryClient } from '../../api';
  import type { components } from '../../api/schema';
  import Dialog from '../../components/Dialog.svelte';
  import { m } from '../../paraglide/messages';
  import { lyricsKey } from './lyrics-query.svelte';

  let { id, search, warning }: { id: number; search: boolean; warning: boolean } = $props();
  let trigger: HTMLButtonElement | undefined = $state();
  let open = $state(false);
  let busy = $state(false);
  let error = $state('');
  let preview = $state<components['schemas']['LyricsPreview']>();
  const controller = new AbortController();
  onDestroy(() => controller.abort());

  async function lookup() {
    busy = true;
    error = '';
    try {
      preview = body(
        await api.POST('/api/tracks/{id}/lyrics/preview', {
          params: { path: { id } },
          signal: controller.signal
        })
      );
      open = true;
    } catch (e) {
      if (e instanceof ApiError && e.status === 409) error = m.lyrics_changed();
      else error = e instanceof ApiError && e.status === 404 ? m.lyrics_none() : m.lyrics_offline();
    } finally {
      busy = false;
    }
  }

  async function confirm() {
    if (!preview || busy) return;
    busy = true;
    const queryKey = lyricsKey(id);
    try {
      const result = body(
        await api.POST('/api/tracks/{id}/lyrics/confirm', {
          params: { path: { id } },
          body: { token: preview.token, replace_without_backup: true }
        })
      );
      void queryClient.cancelQueries({ queryKey, exact: true });
      queryClient.setQueryData(queryKey, result);
    } catch (e) {
      error =
        e instanceof ApiError && e.status === 409 ? m.lyrics_changed() : m.lyrics_save_failed();
    } finally {
      busy = false;
      open = false;
    }
  }
</script>

<div class="review">
  {#if warning}<div>{m.lyrics_timing()}</div>{/if}
  {#if error}<div role="status">{error}</div>{/if}
  {#if search}
    <button
      type="button"
      class="btn btn-secondary"
      bind:this={trigger}
      disabled={busy}
      onclick={lookup}
    >
      {busy && !open ? m.lyrics_busy() : m.lyrics_search_again()}
    </button>
  {/if}
</div>

<Dialog
  bind:open
  title={m.lyrics_replace_title()}
  description={preview?.replaces_file
    ? m.lyrics_replace_file()
    : preview?.storage === 'data'
      ? m.lyrics_replace_database()
      : m.lyrics_create_file()}
  closeLabel={m.close()}
  returnFocus={() => trigger}
  {busy}
>
  <div data-lyrics-preview>{preview?.lines.map((line) => line.value).join('\n')}</div>
  {#snippet footer()}
    <button type="button" class="btn btn-secondary" disabled={busy} onclick={() => (open = false)}>
      {m.cancel()}
    </button>
    <button type="button" class="btn btn-primary" disabled={busy} onclick={confirm}>
      {m.lyrics_replace()}
    </button>
  {/snippet}
</Dialog>

<style>
  .review {
    display: grid;
    justify-items: center;
    gap: 6px;
    color: var(--text-2);
    font-size: 13px;
    text-align: center;
    padding: 4px 0;
  }

  [data-lyrics-preview] {
    color: var(--text-2);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
</style>
