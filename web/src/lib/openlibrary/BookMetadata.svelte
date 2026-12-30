<script lang="ts">
  import { tick } from 'svelte';
  import { createQuery } from '@tanstack/svelte-query';
  import { api, ApiError } from '../api';
  import { bookDetail } from '../audiobooks/api';
  import Button from '../components/Button.svelte';
  import DialogSteps from '../components/DialogSteps.svelte';
  import Dialog from '../components/Dialog.svelte';
  import MetadataSearch from '../components/MetadataSearch.svelte';
  import MetadataStatus from '../components/MetadataStatus.svelte';
  import ServiceOffline from '../components/ServiceOffline.svelte';
  import { toast } from '../components/toast.svelte';
  import { m } from '../paraglide/messages';
  import { getLocale } from '../paraglide/runtime';
  import Compare from './Compare.svelte';
  import { importBook, refreshRequest, undoBook } from './import';
  import Loading from './Loading.svelte';
  import type { Search, ImportRequest } from './openlibrary';
  import { onOpenBookMetadata } from './panel';
  import Works from './Works.svelte';

  let id = $state(0);
  let open = $state(false);
  let field = $state<HTMLInputElement>();
  let query = $state('');
  let words = '';
  let results = $state<Search>();
  let works = $state<Works>();
  let picked = $state(0);
  let busy = $state(false);
  let review = $state(false);
  let back = $state(false);
  let retry = $state<() => void>();
  let request = $state<ImportRequest>();
  let importing = $state(false);
  let calls = 0;
  let plot: HTMLElement | undefined;
  let returnFocus = $state<HTMLElement>();
  const detail = createQuery(() => bookDetail(id, open));
  const previous = $derived(detail.data?.import);
  const found = $derived(results?.results[picked]);
  const more = $derived(results && results.page * 10 < results.total && results.page < 50);
  const steps = [m.openlibrary_step_search(), m.openlibrary_step_review()];

  function close() {
    calls++;
    open = false;
  }

  function failed(error: unknown, again?: () => void) {
    if (error instanceof ApiError && error.code === 'stale_import') {
      toast(m.openlibrary_stale_import());
    } else if (error instanceof ApiError && error.status === 409) {
      close();
      toast(m.openlibrary_disabled());
    } else if (error instanceof ApiError && error.status === 502) {
      retry = again;
    } else if (!(error instanceof ApiError && error.status === 403)) {
      toast(m.error_generic());
    }
  }

  async function search(q: string, page = 1, trigger?: EventTarget | null) {
    const call = ++calls;
    const typed = query;
    busy = true;
    retry = undefined;
    if (page === 1) {
      results = undefined;
      back = false;
      picked = 0;
      words = q;
    }
    try {
      const { data } = await api.POST('/api/audiobooks/{id}/openlibrary/search', {
        params: { path: { id } },
        body: { q, page }
      });
      if (call !== calls || !data) return;
      if (page === 1 && query === typed) query = data.query;
      results = results ? { ...data, results: [...results.results, ...data.results] } : data;
      if (page > 1 && !more && document.activeElement === trigger) {
        await tick();
        if (call === calls) works?.focusPicked();
      }
    } catch (error) {
      if (call === calls) failed(error, () => search(q, page));
    } finally {
      if (call === calls) busy = false;
    }
  }

  $effect(() =>
    onOpenBookMetadata((bookId, fromPlot) => {
      plot = fromPlot;
      returnFocus = undefined;
      id = bookId;
      query = '';
      review = false;
      importing = false;
      open = true;
      void search('');
    })
  );

  function next() {
    if (!found || !detail.data || busy || importing) return;
    request = undefined;
    retry = undefined;
    review = true;
  }

  async function save(body: ImportRequest) {
    if (importing) return;
    const call = ++calls;
    retry = undefined;
    importing = true;
    try {
      const imported = await importBook(id, body);
      if (call !== calls || !imported) return;
      // A new synopsis removes the search button before or after the dialog closes.
      returnFocus = plot;
      close();
      const book = id;
      toast(imported.message, 10000, {
        label: m.undo(),
        run: () =>
          void undoBook(book, imported.revision).then(() => toast(m.openlibrary_undone()), failed)
      });
    } catch (error) {
      if (call === calls)
        failed(error, () => {
          if (body.refresh) void save(body);
          else if (request) void save(request);
        });
    } finally {
      if (call === calls) importing = false;
    }
  }
  function refresh() {
    if (previous) void save(refreshRequest(previous));
  }
</script>

<Dialog
  bind:open={() => open, close}
  title={m.openlibrary_title()}
  closeLabel={m.close()}
  initialFocus={() => field}
  returnFocus={() => (returnFocus?.isConnected ? returnFocus : undefined)}
  wide
>
  {#snippet subhead()}
    <DialogSteps label={m.openlibrary_steps()} {steps} current={Number(review)} />
  {/snippet}
  {#if retry}
    <ServiceOffline
      title={m.openlibrary_offline()}
      hint={m.openlibrary_offline_hint()}
      onretry={retry}
    />
  {/if}
  {#if review && found && detail.data}
    <div inert={importing}>
      <Compare detail={detail.data} {found} bind:request onerror={failed} />
    </div>
  {:else}
    {#if previous}
      <div class="previous">
        <p>
          {m.openlibrary_imported_at({
            date: new Date(previous.imported_at * 1000).toLocaleDateString(getLocale()),
            title: previous.work_title
          })}
        </p>
        <Button icon="refresh" onclick={refresh} disabled={importing || busy} aria-busy={importing}>
          {m.openlibrary_refresh()}
        </Button>
      </div>
    {/if}
    <MetadataSearch
      bind:field
      bind:query
      label={m.openlibrary_query()}
      placeholder={m.openlibrary_query_placeholder()}
      submit={m.openlibrary_search()}
      disabled={importing}
      onsearch={search}
    />
    {#if results?.results.length}
      <MetadataStatus
        role="status"
        message={m.openlibrary_results_count({ count: results.total, query: results.query })}
      />
      <Works
        bind:this={works}
        results={results.results}
        bind:picked
        oncontinue={next}
        focus={back}
      />
      {#if more}
        <Button
          aria-disabled={busy || importing}
          onclick={(event) =>
            !busy && !importing && results && search(words, results.page + 1, event.currentTarget)}
        >
          {m.openlibrary_more()}
        </Button>
      {/if}
    {:else if results}
      <MetadataStatus
        role="status"
        message={m.openlibrary_empty()}
        hint={m.openlibrary_empty_hint()}
      />
    {/if}
    {#if busy}<Loading label={m.openlibrary_searching()} />{/if}
    {#if detail.isError}<p role="alert">{m.error_generic()}</p>{/if}
  {/if}
  {#snippet footer()}
    <p class="notice">{m.openlibrary_notice()}</p>
    {#if review}
      <Button
        disabled={importing}
        onclick={() => {
          back = true;
          review = false;
          retry = undefined;
        }}
      >
        {m.openlibrary_back()}
      </Button>
    {/if}
    <Button onclick={close}>{m.openlibrary_cancel()}</Button>
    {#if review}
      <Button
        variant="primary"
        disabled={importing || !request}
        aria-busy={importing}
        onclick={() => request && save(request)}
      >
        {request?.use_cover ? m.openlibrary_import_cover() : m.openlibrary_import()}
      </Button>
    {:else}
      <Button
        variant="primary"
        disabled={!found || !detail.data || busy || importing}
        onclick={next}
      >
        {m.openlibrary_continue()}
      </Button>
    {/if}
  {/snippet}
</Dialog>

<style>
  p {
    margin: 0;
  }

  .notice {
    flex: 1;
    color: var(--text-subtle);
    font-size: var(--font-size-sm);
  }
  .previous {
    display: flex;
    align-items: center;
    justify-content: space-between;
    flex-wrap: wrap;
    gap: 12px;
    overflow-wrap: anywhere;
  }
  .notice {
    min-width: 145px;
  }
  @media (max-width: 640px) {
    .notice {
      flex-basis: 100%;
    }
    .previous :global(button),
    .notice ~ :global(button) {
      white-space: normal;
      max-width: 100%;
      padding: 6px 12px;
    }
  }
</style>
