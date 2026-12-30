<script lang="ts">
  import { onMount } from 'svelte';
  import { api, ApiError, body } from '../../api';
  import type { components } from '../../api/schema';
  import Button from '../../components/Button.svelte';
  import Dialog from '../../components/Dialog.svelte';
  import { m } from '../../paraglide/messages';
  import { keepUnchanged, type Comparison, type Selection } from './decision';
  import FieldComparison from './FieldComparison.svelte';
  import StorageChoice from './StorageChoice.svelte';
  import { reasonOf } from './status';

  let {
    albumId,
    book = false,
    title,
    onclose,
    onresolved
  }: {
    albumId: number;
    book?: boolean;
    title: string;
    onclose: () => void;
    onresolved: () => void;
  } = $props();
  const url = $derived(
    book
      ? '/api/admin/library/audiobooks/{id}/comparison'
      : '/api/admin/library/albums/{id}/comparison'
  );
  const params = $derived({ path: { id: albumId } });
  let open = $state(true);
  let busy = $state(false);
  let resolved = $state(false);
  let comparison = $state.raw<Comparison>();
  let selected = $state<Selection>({});
  let removal = $state<'recreate' | 'keep_database' | 'restore_tags'>();
  let changed = $state(false);
  let error = $state('');
  let unavailable = $state(false);
  let cancel = $state<HTMLButtonElement>();
  const missing = $derived(comparison?.issue === 'missing');
  const local = $derived(comparison?.destination === 'data');
  const overwrite = $derived(comparison?.issue === 'changed' && !local);
  const fields = $derived(comparison && !comparison.issue ? comparison.differences.length : 0);
  const chosen = $derived(Object.keys(selected).length);
  const ready = $derived(
    missing ? !!removal : overwrite ? changed : fields > 0 && fields === chosen
  );
  const controller = new AbortController();

  onMount(() => {
    void load();
    return () => controller.abort();
  });
  $effect(() => {
    if (!open && !resolved) onclose();
  });

  async function load() {
    unavailable = false;
    error = '';
    try {
      const next = body(await api.GET(url, { params, signal: controller.signal }));
      if (comparison) {
        selected = keepUnchanged(comparison, next, selected);
        if (
          !next.failure ||
          comparison.issue !== next.issue ||
          comparison.destination !== next.destination
        ) {
          removal = undefined;
          changed = false;
        }
        error = next.failure
          ? m.decision_failed({ reason: reasonOf({ reason: next.failure }) })
          : m.resolve_changed();
      }
      comparison = next;
    } catch {
      unavailable = true;
    }
  }

  async function apply() {
    if (!comparison || !ready || busy || unavailable) return;
    busy = true;
    error = '';
    const action = missing ? removal : overwrite ? 'database' : 'fields';
    if (!action) {
      busy = false;
      return;
    }
    const request: components['schemas']['AlbumResolution'] = {
      revision: comparison.revision,
      action
    };
    if (action === 'fields') request.fields = selected;
    try {
      await api.POST(url, { params, body: request });
      resolved = true;
      open = false;
      onresolved();
    } catch (e) {
      if (e instanceof ApiError && e.status === 409) await load();
      else error = m.save_failed();
    } finally {
      busy = false;
    }
  }
</script>

<Dialog
  bind:open
  {busy}
  title={missing ? m.removed_title() : m.resolve_title()}
  description={title}
  closeLabel={m.close()}
  initialFocus={() => cancel}
  wide={!missing}
>
  {#if error}<p role="alert">{error}</p>{/if}
  {#if unavailable}
    <p role="alert">{m.state_error_title()}</p>
    <Button onclick={load}>{m.state_retry()}</Button>
  {:else if !comparison}
    <p role="status">{m.state_loading()}</p>
  {:else if missing}
    <p>{m.removed_intro()}</p>
    <fieldset disabled={busy} aria-label={m.removed_title()}>
      {#if !local}
        <StorageChoice
          name="removed"
          title={m.removed_recreate()}
          hint={m.removed_recreate_hint()}
          checked={removal === 'recreate'}
          onchange={() => (removal = 'recreate')}
        />
      {/if}
      <StorageChoice
        name="removed"
        title={m.removed_keep()}
        hint={m.removed_keep_hint()}
        checked={removal === 'keep_database'}
        onchange={() => (removal = 'keep_database')}
      />
      <StorageChoice
        name="removed"
        title={m.removed_restore()}
        hint={m.removed_restore_hint()}
        checked={removal === 'restore_tags'}
        onchange={() => (removal = 'restore_tags')}
      />
    </fieldset>
  {:else if fields}
    <FieldComparison {comparison} bind:selected {busy} />
  {:else if overwrite}
    <label>
      <input type="checkbox" disabled={busy} bind:checked={changed} />
      {m.resolve_overwrite()}
    </label>
  {:else}
    <p>{m.resolve_unavailable()}</p>
  {/if}
  {#snippet footer()}
    {#if fields}<span role="status">
        {m.resolve_progress({ done: chosen, total: fields })}
      </span>{/if}
    <button
      class="btn btn-secondary"
      type="button"
      bind:this={cancel}
      disabled={busy}
      onclick={() => (open = false)}
    >
      {m.cancel()}
    </button>
    <Button variant="primary" disabled={!ready || busy || unavailable} onclick={apply}>
      {missing ? m.removed_confirm() : local ? m.resolve_apply_db() : m.resolve_apply()}
    </Button>
  {/snippet}
</Dialog>

<style>
  fieldset {
    display: grid;
    gap: 10px;
    border: none;
    padding: 0;
    margin: 0;
    min-width: 0;
  }
  span {
    margin-right: auto;
    font-size: var(--font-size-sm);
    color: var(--text-muted);
  }
  p {
    margin: 0;
    color: var(--text-2);
    overflow-wrap: anywhere;
  }
  p[role='alert'] {
    color: var(--danger-text);
    background: var(--danger-bg);
    border: 1px solid var(--danger-border);
    padding: 12px 14px;
    border-radius: 14px;
  }
  label {
    display: flex;
    align-items: start;
    gap: 8px;
    cursor: pointer;
  }
  input {
    accent-color: var(--accent);
  }
  @media (max-width: 640px) {
    span {
      width: 100%;
    }
  }
</style>
