<script lang="ts">
  import CoverAi from './CoverAi.svelte';
  import { getLocale } from '../../paraglide/runtime';
  import { aiErrorMessage } from '../../ai/ai';
  import { tick } from 'svelte';
  import { api, ApiError, keys, queryClient } from '../../api';
  import Button from '../../components/Button.svelte';
  import Dialog from '../../components/Dialog.svelte';
  import { toast } from '../../components/toast.svelte';
  import { m } from '../../paraglide/messages';
  import type { Me, Features } from '../../shell/session';
  import {
    coverPrompt,
    generateCover,
    chooseCover,
    coverFileOk,
    coverTypes,
    uploadCover,
    deleteCover,
    type CoverImage
  } from '../cover';
  import { coverPanelKey, coverPanelQuery, type Playlist } from '../queries';
  import CoverHistory from './CoverHistory.svelte';
  import CoverPreview from './CoverPreview.svelte';
  import CoverInfo from './CoverInfo.svelte';
  import CoverKinds from './CoverKinds.svelte';
  import {
    generationError,
    genOff,
    type GenerationError,
    availability,
    initial,
    preview,
    select,
    type Kind,
    type Selection
  } from './panel';

  let {
    open = $bindable(false),
    playlist,
    me,
    features,
    returnFocus
  }: {
    open?: boolean;
    playlist: Playlist;
    me?: Me;
    features?: Features | null;
    returnFocus: () => HTMLElement | undefined;
  } = $props();
  const id = $derived(playlist.id);
  const query = coverPanelQuery(
    () => id,
    () => open
  );
  const panel = $derived(query.data);
  const admin = $derived(me?.role === 'admin');
  const available = $derived(
    availability(!!me?.permissions.includes('use_ai'), !!features?.ai_cover)
  );
  let content = $state<HTMLElement>();
  let input = $state<HTMLInputElement>();
  let selection = $state<Selection>();
  let phase = $state<'idle' | 'upload' | 'delete' | 'apply' | 'suggest'>('idle');
  let now = $state(new Date());
  let suggested = $state(false);
  let error = $state<GenerationError>();
  // A file can be uploaded while the image provider is still working.
  let generating = $state(false);
  const canUpload = $derived(phase === 'idle');
  let description = $state('');
  const busy = $derived(phase !== 'idle' || generating);
  const shown = $derived(panel && selection ? preview(panel, selection, busy) : undefined);
  let session = 0;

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
      session++;
      selection = undefined;
      phase = 'idle';
      generating = false;
      description = '';
      suggested = false;
      clear();
    };
  });

  // A live update refreshes the active image without replacing an unfinished selection.
  $effect(() => {
    if (open && panel && !query.isFetching && !selection) {
      selection = initial(panel);
      void tick().then(() => focusTarget()?.focus({ preventScroll: true }));
    }
  });

  function pick(src: Kind) {
    if (panel) selection = select(src, panel.images, selection?.sel);
  }

  function reuse(text: string) {
    description = text;
    clear();
  }

  function clear() {
    error = undefined;
  }

  async function suggest() {
    if (busy) return;
    const token = session;
    phase = 'suggest';
    try {
      const result = await coverPrompt(api, id, getLocale());
      if (token !== session) return;
      reuse(result.prompt);
      suggested = true;
    } catch (e) {
      if (token === session && !(e instanceof ApiError && e.status === 403))
        toast(aiErrorMessage(e) ?? m.cover_ai_prompt_failed());
    } finally {
      if (token === session) phase = 'idle';
    }
  }

  async function generate() {
    if (!panel || genOff(description, busy, panel.usage)) return;
    const token = session;
    const key = coverPanelKey(id);
    generating = true;
    clear();
    try {
      const saved = await generateCover(api, id, description);
      // Finishing in the background is intentional. Refresh history even after closing the dialog.
      await queryClient.invalidateQueries({ queryKey: key });
      if (token === session && selection?.src === 'ai') selection = { src: 'ai', sel: saved.id };
    } catch (e) {
      if (token === session && !(e instanceof ApiError && e.status === 403))
        error = generationError(e);
    } finally {
      if (token === session) generating = false;
    }
  }

  function failure(e: unknown, upload = false) {
    if (e instanceof ApiError && e.status === 403) return;
    const invalid = upload && e instanceof ApiError && [413, 422].includes(e.status);
    toast(invalid ? m.playlist_cover_invalid() : m.playlist_cover_failed());
  }

  async function upload(file?: File) {
    if (!file || !canUpload) return;
    if (!coverFileOk(file)) {
      toast(m.playlist_cover_invalid());
      return;
    }
    const token = session;
    const key = coverPanelKey(id);
    phase = 'upload';
    try {
      const image = await uploadCover(api, id, file);
      await queryClient.invalidateQueries({ queryKey: key });
      if (token === session && selection?.src === 'upload')
        selection = { src: 'upload', sel: image.id };
    } catch (e) {
      if (token === session) failure(e, true);
    } finally {
      if (token === session) phase = 'idle';
    }
  }

  function picked() {
    const file = input?.files?.[0];
    if (input) input.value = '';
    void upload(file);
  }

  async function remove(image: CoverImage) {
    if (busy || image.id === panel?.cover_id) return;
    const token = session;
    const key = coverPanelKey(id);
    phase = 'delete';
    try {
      await deleteCover(api, id, image.id);
      await queryClient.invalidateQueries({ queryKey: key });
      if (token !== session) return;
      if (selection?.sel === image.id && panel)
        selection = select(
          selection.src,
          panel.images.filter((i) => i.id !== image.id)
        );
      toast(m.cover_deleted());
    } catch (e) {
      if (token === session) failure(e);
      await queryClient.invalidateQueries({ queryKey: key });
    } finally {
      if (token === session) phase = 'idle';
    }
  }

  async function apply() {
    if (!shown?.canApply) return;
    const token = session;
    phase = 'apply';
    try {
      await chooseCover(
        api,
        id,
        shown.image ? { mode: 'image', image_id: shown.image.id } : { mode: 'collage' }
      );
      if (token === session) open = false;
      toast(m.cover_applied());
    } catch (e) {
      if (token === session) failure(e);
    } finally {
      await queryClient.invalidateQueries({ queryKey: keys.playlists });
      if (token === session) phase = 'idle';
    }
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
            generating={generating && selection.src === 'ai'}
            {id}
            name={playlist.name}
            src={selection.src}
            image={shown.image}
            collage={panel.collage}
            current={shown.appliedHere}
            busy={!canUpload}
            uploading={phase === 'upload'}
            {now}
            {upload}
            chooseFile={() => input?.click()}
          />
          <CoverKinds src={selection.src} {available} {admin} {pick} />
        </div>
        {#if selection.src === 'ai' && available === 'available'}
          <CoverAi
            usage={panel.usage}
            bind:description
            {busy}
            {generating}
            suggesting={phase === 'suggest'}
            {suggested}
            {error}
            {clear}
            {suggest}
            {generate}
          />
        {:else}
          <CoverInfo
            src={selection.src}
            {available}
            {admin}
            selected={!!shown.image}
            busy={!canUpload}
            chooseFile={() => input?.click()}
          />
        {/if}
      </div>
      <CoverHistory
        {generating}
        {id}
        {panel}
        {busy}
        image={shown.image}
        {now}
        pick={(item) => (selection = { src: item.source === 'ai' ? 'ai' : 'upload', sel: item.id })}
        reuse={available === 'available' ? reuse : undefined}
        {remove}
      />
    </div>
    <span role="status" class="visually-hidden">
      {phase === 'upload' ? m.cover_uploading() : ''}
    </span>
  {:else if query.isError}
    <p class="status" role="alert">{m.playlist_cover_failed()}</p>
  {:else}
    <p class="status" role="status">{m.state_loading()}</p>
  {/if}
  {#snippet footer()}
    <p class="note">{shown?.note}</p>
    <Button onclick={() => (open = false)}>{m.cancel()}</Button>
    <Button variant="primary" disabled={!shown?.canApply} onclick={apply}>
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
