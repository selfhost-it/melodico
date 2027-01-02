<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { api, ApiError, body } from '../../api';
  import Button from '../../components/Button.svelte';
  import Dialog from '../../components/Dialog.svelte';
  import { formatNumber } from '../../i18n/format';
  import { m } from '../../paraglide/messages';
  import { refreshIssues } from './issues';
  import { decisions, endpoint, groups, type Review, type Choices, type Row } from './recordings';
  import RecordingPair from './RecordingPair.svelte';

  let {
    albumId,
    title,
    onclose,
    onresolved
  }: {
    albumId: number;
    title: string;
    onclose: () => void;
    onresolved: () => void;
  } = $props();
  const params = $derived({ path: { id: albumId } });
  let review = $state.raw<Review>();
  let choices = $state<Choices>({});
  let busy = $state(false);
  let pending = $state(false);
  let error = $state('');
  let cancel = $state<HTMLButtonElement>();
  let preview = $state<number>();
  const controller = new AbortController();
  const sections = $derived(groups(review?.rows ?? []));
  const selected = $derived(decisions(review?.rows ?? [], choices));
  const headings = $derived({
    position: m.recordings_position(),
    guests: m.recordings_guests(),
    individual: m.recordings_individual()
  });

  onMount(() => {
    void load();
    return () => controller.abort();
  });

  async function load() {
    review = undefined;
    preview = undefined;
    choices = {};
    error = '';
    try {
      review = body(await api.GET(endpoint, { params, signal: controller.signal }));
    } catch (e) {
      if (e instanceof ApiError && e.status === 409) {
        error = m.recordings_unavailable();
        void refreshIssues();
      } else error = m.state_error_title();
    }
  }

  function mark(rows: Row[], same: boolean) {
    for (const row of rows) {
      if (choices[row.track_id] !== false && row.can_confirm)
        choices[row.track_id] = same ? true : undefined;
    }
  }

  function close() {
    if (busy) return;
    if (pending) onresolved();
    else onclose();
  }

  async function save() {
    if (!review || !selected.length || busy || pending) return;
    busy = true;
    error = '';
    try {
      const { response } = await api.POST(endpoint, {
        params,
        body: { revision: review.revision, decisions: selected }
      });
      if (response.status === 202) {
        pending = true;
        error = m.recordings_pending();
        void refreshIssues();
      } else onresolved();
    } catch (e) {
      if (e instanceof ApiError && e.status === 409) {
        review = undefined;
        preview = undefined;
        choices = {};
        error = m.sync_changed();
        void refreshIssues();
      } else error = m.sync_action_failed();
    } finally {
      busy = false;
      if (pending) {
        await tick();
        cancel?.focus();
      }
    }
  }
</script>

<Dialog
  bind:open={
    () => true,
    (value) => {
      if (!value) close();
    }
  }
  {busy}
  title={m.recordings_open()}
  description={title}
  closeLabel={m.close()}
  initialFocus={() => cancel}
  wide
>
  {#if review}
    <p>{m.recordings_intro()}</p>
    <div class="explain">
      <p>{m.recordings_same_hint()}</p>
      <p>{m.recordings_different_hint()}</p>
    </div>
    {#each sections as section (section.kind)}
      {@const name = headings[section.kind ?? 'individual']}
      <section aria-label={name}>
        <header>
          <h3>{name} · {formatNumber(section.rows.length)}</h3>
          {#if section.kind && section.rows.length > 1}
            {@const all = section.rows.every((row) => choices[row.track_id] !== undefined)}
            <Button
              variant="ghost"
              disabled={busy ||
                pending ||
                section.rows.every((row) => choices[row.track_id] === false)}
              onclick={() => mark(section.rows, !all)}
            >
              {all ? m.recordings_clear() : m.recordings_select()}
            </Button>
          {/if}
        </header>
        {#if section.kind}<p>{m.recordings_group_hint()}</p>{/if}
        <div class="pairs">
          {#each section.rows as row, i (row.track_id)}
            <RecordingPair
              {row}
              busy={busy || pending}
              expanded={i === 0}
              bind:decision={choices[row.track_id]}
              bind:preview
            />
          {/each}
        </div>
      </section>
    {/each}
    {#if review.destination === 'data'}<p>{m.recordings_database()}</p>{/if}
  {:else if error}
    <p role="alert">{error}</p>
    <Button disabled={busy} onclick={load}>{m.recordings_reload()}</Button>
  {:else}
    <p role="status">{m.state_loading()}</p>
  {/if}
  {#snippet footer()}
    {#if review}
      {#if error}<p role="alert">{error}</p>{/if}
      <span role="status">
        {m.recordings_progress({
          count: formatNumber(selected.length),
          total: formatNumber(review.rows.length)
        })}
      </span>
    {/if}
    <button
      class="btn btn-secondary"
      type="button"
      disabled={busy}
      bind:this={cancel}
      onclick={close}
    >
      {pending ? m.close() : m.cancel()}
    </button>
    <Button variant="primary" disabled={!selected.length || busy || pending} onclick={save}>
      {review?.destination === 'data' ? m.resolve_apply_db() : m.recordings_apply()}
    </Button>
  {/snippet}
</Dialog>

<style>
  .explain {
    border-radius: 12px;
    padding: 12px 14px;
    background: var(--white-04);
  }
  .explain p {
    color: var(--text-2);
  }
  .explain p + p {
    margin-top: 4px;
  }
  section {
    flex: none;
    min-width: 0;
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 4px 12px;
    flex-wrap: wrap;
  }
  h3,
  p {
    margin: 0;
  }
  h3 {
    font-size: var(--font-size-base);
  }
  p,
  span {
    font-size: var(--font-size-md);
    color: var(--text-muted);
  }
  section p {
    margin-top: 4px;
  }
  span {
    margin-right: auto;
  }
  .pairs {
    margin-top: 12px;
    border: 1px solid var(--white-12);
    border-radius: 14px;
  }
  [role='alert'] {
    color: var(--danger-text);
    flex-basis: 100%;
  }
  @media (max-width: 600px) {
    span {
      flex-basis: 100%;
    }
  }
</style>
