<script lang="ts">
  import { api, keys, queryClient } from '../api';
  import type { components } from '../api/schema';
  import Button from '../components/Button.svelte';
  import Cover from '../components/Cover.svelte';
  import Dialog from '../components/Dialog.svelte';
  import Icon from '../components/Icon.svelte';
  import { toast } from '../components/toast.svelte';
  import { move } from '../deezer/deezer';
  import { failed as refused } from '../deezer/importing';
  import ServiceOffline from '../components/ServiceOffline.svelte';
  import { m } from '../paraglide/messages';

  type Found = components['schemas']['DeezerArtist'];

  /**
   * "Cerca artista" on the card of an artist without a picture: opening it
   * searches Deezer for the name of the artist (the user's action lets melodico ask Deezer);
   * the arrows choose among the artists found with a picture, "Usa questa immagine" sets it.
   */
  let { id, name, tabindex }: { id: number; name: string; tabindex?: number } = $props();

  let open = $state(false);
  let query = $state('');
  let results: Found[] | undefined = $state();
  let picked = $state(0);
  let busy = $state(false);
  let failed = $state(false);
  let saving = $state(false);
  let field = $state<HTMLInputElement>();
  const radios: HTMLButtonElement[] = $state([]);
  /** The last search: the answer of an older one is too late. */
  let calls = 0;

  async function search(words: string) {
    const call = ++calls;
    busy = true;
    failed = false;
    try {
      const { data } = await api.POST('/api/artists/{id}/deezer/search', {
        params: { path: { id } },
        body: { q: words }
      });
      if (call !== calls || !data) return;
      if (!words) query = data.query;
      results = data.results;
      picked = 0;
    } catch {
      if (call !== calls) return;
      results = undefined;
      failed = true;
    } finally {
      if (call === calls) busy = false;
    }
  }

  function toggle(next: boolean) {
    if (next && !open) {
      query = '';
      results = undefined;
      void search('');
    }
    if (!next) calls++;
    open = next;
  }

  function submit(event: SubmitEvent) {
    event.preventDefault();
    void search(query);
  }

  function keydown(event: KeyboardEvent) {
    const next = move(picked, event.key, results?.length ?? 0);
    if (next === undefined) return;
    event.preventDefault();
    picked = next;
    radios[next]?.focus();
  }

  async function save() {
    const found = results?.[picked];
    if (!found || saving) return;
    saving = true;
    try {
      await api.PUT('/api/artists/{id}/image', {
        params: { path: { id } },
        body: { deezer_artist_id: found.id }
      });
      toggle(false);
      toast(m.artist_picture_set({ name }));
      await queryClient.invalidateQueries({ queryKey: keys.artists });
    } catch (e) {
      refused(e);
    } finally {
      saving = false;
    }
  }
</script>

<Dialog
  bind:open={() => open, toggle}
  title={m.artist_picture_title({ name })}
  closeLabel={m.close()}
  initialFocus={() => field}
>
  {#snippet trigger(props)}
    <button
      {...props}
      type="button"
      class="img-add"
      aria-label={m.artist_picture_search_for({ name })}
      {tabindex}
    >
      {m.artist_picture_search()}
    </button>
  {/snippet}
  <form class="search" onsubmit={submit}>
    <label class="field" data-focus-ring>
      <Icon name="search" size={18} />
      <span class="visually-hidden">{m.artist_picture_query()}</span>
      <input type="search" bind:value={query} bind:this={field} maxlength={200} />
    </label>
    <Button type="submit" variant="primary">{m.deezer_search()}</Button>
  </form>
  <div aria-live="polite" aria-busy={busy}>
    {#if busy}
      <p class="muted">{m.deezer_searching()}</p>
    {:else if failed}
      <ServiceOffline
        title={m.deezer_offline()}
        hint={m.deezer_offline_hint()}
        onretry={() => void search(query)}
      />
    {:else if results?.length === 0}
      <p class="muted">{m.artist_picture_empty()}</p>
    {/if}
  </div>
  {#if !busy && results?.length}
    <div class="results" role="radiogroup" aria-label={m.artist_picture_results()}>
      {#each results as found, i (found.id)}
        <button
          type="button"
          role="radio"
          class="result"
          aria-checked={i === picked}
          tabindex={i === picked ? 0 : -1}
          bind:this={radios[i]}
          onclick={() => (picked = i)}
          onkeydown={keydown}
        >
          <span class="picture">
            <Cover src="/api/deezer/artists/{found.id}/picture?size=128" seed={found.name} />
          </span>
          <span class="text">
            <span class="name">{found.name}</span>
            <span class="muted">{m.albums_count({ count: found.albums })}</span>
          </span>
        </button>
      {/each}
    </div>
  {/if}
  {#snippet footer()}
    <p class="muted notice">{m.settings_deezer_notice()}</p>
    <Button onclick={() => toggle(false)}>{m.deezer_cancel()}</Button>
    <Button
      variant="primary"
      icon="check"
      disabled={saving || !results?.length}
      onclick={() => void save()}
    >
      {m.artist_picture_use()}
    </Button>
  {/snippet}
</Dialog>

<style>
  p {
    margin: 0;
  }

  .img-add {
    position: absolute;
    z-index: 2;
    left: 10px;
    bottom: 10px;
    height: 32px;
    padding: 0 12px;
    border: 1px solid var(--white-18);
    border-radius: var(--radius-full);
    background: rgba(11, 11, 15, 0.6);
    color: var(--text);
    font: inherit;
    font-size: var(--font-size-xs);
    font-weight: 600;
    cursor: pointer;
  }

  .search,
  .field,
  .result {
    display: flex;
    align-items: center;
    gap: var(--space-2);
  }

  .field {
    flex: 1;
    /* The field narrows on a phone: "Cerca" stays inside the dialog. */
    min-width: 0;
    height: 48px;
    padding: 0 14px;
    border: 1px solid var(--white-18);
    border-radius: 12px;
    background: var(--surface-field);
    color: var(--text-muted);
  }

  .field:focus-within {
    outline: 2px solid var(--focus);
    outline-offset: 2px;
  }

  input {
    flex: 1;
    min-width: 0;
    border: 0;
    background: transparent;
    color: var(--text);
    font: inherit;
    outline: none;
  }

  .results {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .result {
    padding: 8px 12px 8px 8px;
    border: 1px solid var(--white-08);
    border-radius: 14px;
    background: transparent;
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .result[aria-checked='true'] {
    border-color: var(--accent);
  }

  .picture {
    flex: none;
    width: 56px;
    height: 56px;
    border-radius: 50%;
    overflow: hidden;
  }

  .text {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .name {
    font-weight: 600;
  }

  .muted {
    color: var(--text-muted);
    font-size: var(--font-size-sm);
  }

  .notice {
    flex: 1;
  }
</style>
