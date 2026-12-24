<script lang="ts">
  import CoverAi from './CoverAi.svelte';
  import { tick, untrack } from 'svelte';
  import Button from '../../components/Button.svelte';
  import Dialog from '../../components/Dialog.svelte';
  import { m } from '../../paraglide/messages';
  import type { Me, Features } from '../../shell/session';
  import { coverTypes } from '../cover';
  import { coverPanelQuery, type Playlist } from '../queries';
  import { CoverOperations } from './operations.svelte';
  import CoverHistory from './CoverHistory.svelte';
  import CoverPreview from './CoverPreview.svelte';
  import CoverInfo from './CoverInfo.svelte';
  import CoverKinds from './CoverKinds.svelte';
  import { availability, initial, select, type Kind } from './panel';

  let {
    open = $bindable(false),
    playlist,
    me,
    features,
    returnFocus
  }: {
    open?: boolean;
    playlist: Playlist;
    me: Me;
    features?: Features | null;
    returnFocus: () => HTMLElement | undefined;
  } = $props();
  // PlaylistHead keys the dialog by user and playlist. A cancelled query
  // can still consult its options while the detail is being unmounted.
  const id = untrack(() => playlist.id);
  const query = coverPanelQuery(id, () => open);
  const panel = $derived(query.data);
  const admin = $derived(me.role === 'admin');
  const available = $derived(availability(me.permissions.includes('use_ai'), !!features?.ai_cover));
  let content = $state<HTMLElement>();
  let input = $state<HTMLInputElement>();
  let now = $state(new Date());
  const ops = new CoverOperations(
    untrack(() => me.id),
    id,
    () => panel,
    () => (open = false)
  );
  const selection = $derived(ops.selection);
  const shown = $derived(ops.shown);

  function focusTarget() {
    return (
      content?.querySelector<HTMLElement>('[role=radio][aria-checked=true]:enabled') ??
      content?.querySelector<HTMLElement>('[role=radio]:enabled') ??
      undefined
    );
  }

  $effect(() => {
    if (!open) return;
    now = new Date();
    const timer = setInterval(() => (now = new Date()), 15000);
    return () => {
      clearInterval(timer);
      ops.reset();
    };
  });

  // A live update refreshes the active image without replacing an unfinished selection.
  $effect(() => {
    if (open && panel && !query.isFetching && !selection) {
      ops.selection = initial(panel);
      void tick().then(() => focusTarget()?.focus({ preventScroll: true }));
    }
  });

  function pick(src: Kind) {
    if (panel) ops.selection = select(src, panel.images, selection?.sel);
  }

  function picked() {
    const file = input?.files?.[0];
    if (input) input.value = '';
    void ops.upload(file);
  }
</script>

<Dialog
  xl
  bind:open
  title={m.cover_dialog_title()}
  closeLabel={m.close()}
  initialFocus={focusTarget}
  {returnFocus}
>
  {#snippet subhead()}
    <p class="subtitle">
      {m.cover_dialog_subhead({
        name: playlist.name,
        tracks: m.tracks_count({ count: playlist.track_count })
      })}
    </p>
  {/snippet}
  {#if panel && selection && shown}
    <div class="body">
      <div class="grid" bind:this={content}>
        <div class="left">
          <input
            type="file"
            accept={coverTypes.join(',')}
            hidden
            bind:this={input}
            onchange={picked}
          />
          <CoverPreview
            generating={ops.generating && selection.src === 'ai'}
            {id}
            name={playlist.name}
            src={selection.src}
            image={shown.image}
            collage={panel.collage}
            current={shown.appliedHere}
            busy={!ops.canUpload}
            uploading={ops.phase === 'upload'}
            {now}
            upload={ops.upload}
            chooseFile={() => input?.click()}
          />
          <CoverKinds src={selection.src} {available} {admin} {pick} />
        </div>
        {#if selection.src === 'ai' && available === 'available'}
          <CoverAi
            usage={panel.usage}
            bind:description={ops.description}
            busy={ops.busy}
            generating={ops.generating}
            suggesting={ops.suggesting}
            suggested={ops.suggested}
            error={ops.error}
            clear={ops.clear}
            suggest={ops.suggest}
            generate={ops.generate}
          />
        {:else}
          <CoverInfo
            src={selection.src}
            {available}
            {admin}
            selected={!!shown.image}
            busy={!ops.canUpload}
            chooseFile={() => input?.click()}
          />
        {/if}
      </div>
      <CoverHistory
        generating={ops.generating}
        {id}
        {panel}
        busy={ops.busy}
        image={shown.image}
        {now}
        pick={(item) =>
          (ops.selection = { src: item.source === 'ai' ? 'ai' : 'upload', sel: item.id })}
        reuse={available === 'available' ? ops.reuse : undefined}
        remove={ops.remove}
      />
    </div>
    <span role="status" class="visually-hidden">
      {ops.phase === 'upload' ? m.cover_uploading() : ''}
    </span>
  {:else if query.isError}
    <p class="status" role="alert">{m.playlist_cover_failed()}</p>
  {:else}
    <p class="status" role="status">{m.state_loading()}</p>
  {/if}
  {#snippet footer()}
    <p class="note">{shown?.note}</p>
    <Button onclick={() => (open = false)}>{m.cancel()}</Button>
    <Button variant="primary" disabled={!shown?.canApply} onclick={ops.apply}>
      {m.cover_apply()}
    </Button>
  {/snippet}
</Dialog>

<style>
  .subtitle {
    margin: 2px 0 0;
    color: var(--text-muted);
    font-size: 13px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .body {
    flex: none;
  }
  .grid {
    display: grid;
    grid-template-columns: 340px minmax(0, 1fr);
    gap: 28px;
    padding: 24px;
  }
  .left {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .note {
    flex: 1;
    margin: 0;
    color: var(--text-subtle);
    font-size: 13px;
  }
  .status {
    margin: 24px;
  }
  @media (max-width: 859px) {
    .grid {
      grid-template-columns: minmax(0, 1fr);
    }
    .left {
      justify-self: center;
      width: min(100%, 340px);
    }
    .note {
      flex-basis: 100%;
    }
  }
  @media (max-width: 540px) {
    .grid {
      padding: 16px;
      gap: 20px;
    }
  }
  .body :global(.creating) {
    background: linear-gradient(110deg, #161620 25%, #343442 45%, #161620 65%);
    background-size: 250% 100%;
    animation: shimmer 1.8s linear infinite;
  }
  @keyframes shimmer {
    from {
      background-position: 100% 0;
    }
    to {
      background-position: 0 0;
    }
  }
</style>
