<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { api, ApiError } from '../api';
  import type { components } from '../api/schema';
  import { failureMessage } from '../auth/failures';
  import Icon from '../components/Icon.svelte';
  import Popover from '../components/Popover.svelte';
  import { m } from '../paraglide/messages';

  type Subfolders = components['schemas']['SetupSubfolders'];

  /**
   * "Browse" of step 2 of the setup: the subfolders of a folder of the configuration, to check that it is
   * the right one. Read only: the folders change in the configuration of the server.
   */
  let {
    code,
    root,
    folder,
    onrefused
  }: {
    /** The setup code: there is no session yet. */
    code: string;
    root: components['schemas']['SetupRoot'];
    /** The path of the folder on the server. */
    folder: string;
    /** The setup cannot go on here: the code changed, or the admin exists already. */
    onrefused: (failure: ApiError) => void;
  } = $props();

  // The names from the folder of the configuration down to the one shown.
  let names = $state<string[]>([]);
  let listed = $state<Subfolders | null>(null);
  let error = $state('');
  // The newest request wins: one of an older click or of a closed popover stops.
  let request: AbortController | undefined;
  let place = $state<HTMLElement | null>(null);

  const path = $derived(names.length ? [folder.replace(/\/+$/, ''), ...names].join('/') : folder);

  /** Shows the subfolders of `next`; until they come, and if they do not, the ones before stay. */
  async function open(next: string[]) {
    request?.abort();
    const { signal } = (request = new AbortController());
    error = '';
    try {
      const body = { code, root, path: next.join('/') };
      const { data } = await api.POST('/api/setup/folders', { body, signal });
      if (signal.aborted) return;
      listed = data ?? null;
      names = next;
      // The button pressed may be gone: the focus goes to the path, which tells where one is.
      await tick();
      place?.focus();
    } catch (failure) {
      if (signal.aborted) return;
      const refused =
        failure instanceof ApiError && ['invalid_setup_code', 'setup_done'].includes(failure.code);
      if (refused) onrefused(failure);
      else error = failureMessage(failure);
    }
  }
</script>

<Popover label={m.setup_browse_in({ path: folder })} align="end">
  {#snippet trigger(props)}
    <button {...props} type="button" class="open">{m.setup_browse()}</button>
  {/snippet}
  <!-- Every opening starts again from the folder of the configuration. -->
  <div
    class="browse"
    {@attach () => {
      untrack(() => {
        listed = null;
        names = [];
        void open([]);
      });
      return () => request?.abort();
    }}
  >
    <p class="place" tabindex="-1" bind:this={place}>{path}</p>
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    {#if listed}
      {#if names.length}
        <button type="button" onclick={() => open(names.slice(0, -1))}>
          <Icon name="chevron-up" size={18} />{m.setup_browse_up()}
        </button>
      {/if}
      {#if listed.folders.length}
        <!-- A new list for each folder: the old one would keep its scroll. -->
        {#key path}
          <ul>
            {#each listed.folders as name (name)}
              <li>
                <button type="button" onclick={() => open([...names, name])}>
                  <span class="icon"><Icon name="folder" size={18} /></span>
                  <span class="name">{name}</span>
                </button>
              </li>
            {/each}
          </ul>
        {/key}
      {:else}
        <p class="note">{m.setup_browse_none()}</p>
      {/if}
      {#if listed.more}
        <p class="note">{m.setup_browse_more({ count: listed.folders.length })}</p>
      {/if}
    {:else if !error}
      <p class="note">{m.state_loading()}</p>
    {/if}
  </div>
</Popover>

<style>
  .open {
    flex: none;
    height: 48px;
    padding: 0 18px;
    border: 1px solid var(--white-18);
    border-radius: var(--radius-xl);
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: var(--font-size-md);
    font-weight: 600;
    cursor: pointer;
  }

  .open:hover,
  .open[aria-expanded='true'] {
    border-color: var(--white-40);
    background: var(--white-04);
  }

  .browse {
    display: flex;
    flex-direction: column;
    gap: 6px;
    width: 286px;
    max-width: 100%;
  }

  p {
    margin: 0;
  }

  .place {
    padding: 0 8px 6px;
    font-family: var(--font-mono);
    font-size: var(--font-size-sm);
    color: var(--text-muted);
    overflow-wrap: anywhere;
  }

  /* The focus comes here by itself, as on the heading of a step. */
  .place:focus {
    outline: none;
  }

  .note,
  .error {
    padding: 8px;
    font-size: var(--font-size-md);
  }

  .note {
    color: var(--text-muted);
  }

  .error {
    color: var(--danger);
  }

  ul {
    /* Six rows and a half: the cut one tells that the list scrolls. */
    max-height: 286px;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }

  .browse button {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    min-height: 44px;
    padding: 8px;
    border: 0;
    border-radius: var(--radius-lg);
    background: transparent;
    color: var(--text);
    font: inherit;
    font-size: var(--font-size-md);
    text-align: left;
    cursor: pointer;
  }

  .browse button:hover {
    background: var(--white-08);
  }

  /* Inside the list, which would cut the ring. */
  .browse button:focus-visible {
    outline-offset: -2px;
  }

  .browse :global(svg) {
    flex: none;
  }

  .icon {
    display: flex;
    color: var(--accent);
  }

  .name {
    min-width: 0;
    overflow-wrap: anywhere;
  }
</style>
