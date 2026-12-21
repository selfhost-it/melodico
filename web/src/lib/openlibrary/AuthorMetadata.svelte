<script lang="ts">
  import { tick } from 'svelte';
  import { api, ApiError, queryClient } from '../api';
  import type { components } from '../api/schema';
  import { authorsKey } from '../authors/api';
  import Button from '../components/Button.svelte';
  import Dialog from '../components/Dialog.svelte';
  import SearchField from '../components/SearchField.svelte';
  import ServiceOffline from '../components/ServiceOffline.svelte';
  import { toast } from '../components/toast.svelte';
  import { m } from '../paraglide/messages';
  import Loading from './Loading.svelte';
  import { onOpenAuthorMetadata } from './panel';

  type Search = components['schemas']['OpenLibraryAuthorSearch'];
  let id = 0;
  let open = $state(false);
  let form: HTMLFormElement;
  let fallback: HTMLElement | undefined;
  let returnFocus = $state<HTMLElement>();
  let query = $state('');
  let result = $state<Search>();
  let picked = $state(0);
  let searching = $state(false);
  let saving = $state(false);
  let retry = $state<() => void>();
  let wait = $state<number>();
  let call = 0;
  const selected = $derived(result?.results[picked]);
  const more = $derived(result && result.page < 50 && result.page * 10 < result.total);

  function close() {
    call++;
    open = false;
  }

  function failed(error: unknown, again: () => void) {
    if (error instanceof ApiError) {
      if (error.status === 403) return;
      if (error.status === 409) {
        close();
        toast(m.openlibrary_disabled());
        return;
      }
      if (error.status === 502 || error.status === 429) {
        retry = again;
        wait = error.retryAfter;
        return;
      }
    }
    toast(m.error_generic());
  }

  async function search(q: string, page = 1, trigger?: EventTarget | null) {
    if (saving) return;
    const token = ++call;
    retry = undefined;
    searching = true;
    if (page === 1) {
      result = undefined;
      picked = 0;
    }
    try {
      const { data } = await api.POST('/api/audiobooks/authors/{id}/openlibrary/search', {
        params: { path: { id } },
        body: { q, page }
      });
      if (token !== call || !data) return;
      if (page === 1 && query === q) query = data.query;
      const previous = result?.results ?? [];
      result = { ...data, results: [...previous, ...data.results] };
      if (page > 1 && !more && document.activeElement === trigger) {
        await tick();
        if (token === call) form.querySelector<HTMLInputElement>('input:checked')?.focus();
      }
    } catch (error) {
      if (token === call) failed(error, () => search(q, page));
    } finally {
      if (token === call) searching = false;
    }
  }

  $effect(() =>
    onOpenAuthorMetadata((authorId, tagName, target) => {
      id = authorId;
      fallback = target;
      returnFocus = undefined;
      query = tagName.slice(0, 200);
      open = true;
      void search(query);
    })
  );

  async function save() {
    if (saving || searching || !selected) return;
    const token = ++call;
    retry = undefined;
    saving = true;
    try {
      const { data } = await api.PUT('/api/audiobooks/authors/{id}/openlibrary', {
        params: { path: { id } },
        body: { author_id: selected.id }
      });
      if (token !== call || !data) return;
      returnFocus = fallback;
      await queryClient.invalidateQueries({ queryKey: authorsKey });
      close();
      const message = data.photo_failed
        ? m.openlibrary_author_photo_failed
        : data.photo
          ? m.openlibrary_author_linked
          : m.openlibrary_author_linked_no_photo;
      toast(message({ name: data.name }));
    } catch (error) {
      if (token === call) failed(error, save);
    } finally {
      saving = false;
    }
  }

  function information(author: Search['results'][number]) {
    const years = [author.birth_date, author.death_date].filter(Boolean).join(' – ');
    const count = author.work_count;
    return [years, count != null && m.openlibrary_author_works({ count }), author.top_work]
      .filter(Boolean)
      .join(' · ');
  }
</script>

<Dialog
  bind:open={
    () => open,
    () => {
      if (!saving) close();
    }
  }
  title={m.openlibrary_author_title()}
  closeLabel={m.close()}
  initialFocus={() => form?.querySelector('input') ?? undefined}
  returnFocus={() => (returnFocus?.isConnected ? returnFocus : undefined)}
  busy={saving}
  wide
>
  <form
    bind:this={form}
    onsubmit={(e) => {
      e.preventDefault();
      void search(query);
    }}
  >
    <div class="search">
      <SearchField
        label={m.openlibrary_author_query()}
        placeholder={m.openlibrary_author_query()}
        bind:value={query}
        maxlength={200}
        disabled={saving}
      />
      <Button type="submit" variant="primary" disabled={saving}>{m.openlibrary_search()}</Button>
    </div>
    {#if retry}
      <ServiceOffline
        title={m.openlibrary_offline()}
        hint={wait ? m.openlibrary_author_wait({ seconds: wait }) : m.openlibrary_offline_hint()}
        onretry={retry}
      />
    {/if}
    {#if result?.results.length}
      <p class="count" role="status">
        {m.openlibrary_results_count({ count: result.total, query: result.query })}
      </p>
      <div role="radiogroup" aria-label={m.openlibrary_author_results()}>
        {#each result.results as author, i (i)}
          {@const about = information(author)}
          <label class:chosen={picked === i}>
            <span>
              <strong>{author.name}</strong>
              {#if about}<span>{about}</span>{/if}
              {#if author.alternate_names.length}<small>
                  {author.alternate_names.slice(0, 2).join(', ')}
                </small>{/if}
            </span>
            <input
              type="radio"
              name="author"
              value={i}
              bind:group={picked}
              disabled={saving}
              onkeydown={(e) => {
                if (e.key === 'Enter') {
                  e.preventDefault();
                  void save();
                }
              }}
            />
          </label>
        {/each}
      </div>
      {#if more}
        <Button
          aria-disabled={searching || saving}
          onclick={(event) =>
            !searching && result && search(result.query, result.page + 1, event.currentTarget)}
        >
          {m.openlibrary_more()}
        </Button>
      {/if}
    {:else if result}
      <div class="empty" role="status">
        <strong>{m.openlibrary_author_empty()}</strong>
        <span>{m.openlibrary_author_empty_hint()}</span>
      </div>
    {/if}
    {#if searching}<Loading label={m.openlibrary_searching()} />{/if}
  </form>
  {#snippet footer()}
    <p class="notice">{m.openlibrary_notice()}</p>
    <Button onclick={close} disabled={saving}>{m.openlibrary_cancel()}</Button>
    <Button
      variant="primary"
      onclick={save}
      disabled={!selected || searching || saving}
      aria-busy={saving}
    >
      {m.openlibrary_author_use()}
    </Button>
  {/snippet}
</Dialog>

<style>
  form,
  [role='radiogroup'],
  label > span,
  .empty {
    display: flex;
    flex-direction: column;
    gap: 8px;
    overflow-wrap: anywhere;
  }
  form {
    gap: 16px;
    align-items: flex-start;
  }
  form > div {
    width: 100%;
    min-width: 0;
  }
  .search,
  label {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .search :global(label) {
    min-width: 0;
    flex: 1;
  }
  label {
    border: 1px solid var(--white-08);
    border-radius: 14px;
    padding: 12px 16px;
    color: var(--text-2);
    font-size: 13px;
    cursor: pointer;
  }
  label > span {
    flex: 1;
    min-width: 0;
    gap: 3px;
  }
  label.chosen {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 10%, var(--surface-raised));
  }
  input {
    flex: none;
    width: 20px;
    height: 20px;
    accent-color: var(--accent);
  }
  strong {
    font-size: 15px;
    font-weight: 600;
    color: var(--text);
  }
  p,
  small {
    margin: 0;
    color: var(--text-muted);
    font-size: 12px;
  }
  .count {
    font-weight: 600;
    letter-spacing: 0.14em;
    text-transform: uppercase;
  }
  .empty {
    box-sizing: border-box;
    padding: 32px 16px;
    text-align: center;
    border: 1px dashed var(--white-16);
    border-radius: 16px;
    color: var(--text-muted);
  }
  .notice {
    flex: 1;
    min-width: 145px;
  }
  @media (max-width: 640px) {
    .notice {
      flex-basis: 100%;
    }
    .notice ~ :global(button) {
      white-space: normal;
      max-width: 100%;
      padding: 6px 12px;
    }
  }
</style>
