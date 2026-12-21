<script lang="ts">
  import { resolve } from '$app/paths';
  import { useQueryClient } from '@tanstack/svelte-query';
  import { api, ApiError } from '../api';
  import Button from '../components/Button.svelte';
  import { toast } from '../components/toast.svelte';
  import { m } from '../paraglide/messages';
  import { appPlayer } from '../player/app';
  import type { QueueTrack } from '../player/queue.svelte';
  import { scanKey } from '../shell/session';

  /**
   * The actions of a folder: "Riproduci" and "Aggiungi alla coda" with every track
   * below it, "Apri l’album", "Riscansiona cartella" for who may start a scan.
   */
  let {
    path,
    name,
    playable,
    albumId,
    canScan
  }: {
    path: string;
    name: string;
    playable: boolean;
    albumId?: number;
    canScan: boolean;
  } = $props();

  const queryClient = useQueryClient();

  /** Every track below the folder, album by album, page after page. */
  async function tracks(): Promise<QueueTrack[]> {
    const all: QueueTrack[] = [];
    let cursor: string | undefined;
    do {
      const query = { folder: path, limit: 500, cursor };
      const { data } = await api.GET('/api/tracks', { params: { query } });
      if (!data) break;
      all.push(...data.items);
      cursor = data.next ?? undefined;
    } while (cursor);
    return all;
  }

  /** Hands every track below the folder to `use`; a toast says when they cannot be read. */
  async function withTracks(use: (tracks: QueueTrack[]) => void) {
    let all: QueueTrack[];
    try {
      all = await tracks();
    } catch (e) {
      if (!(e instanceof ApiError && e.status === 403)) toast(m.folders_tracks_failed({ name }));
      return;
    }
    use(all);
  }

  async function rescan() {
    try {
      await api.POST('/api/library/scan', { body: { folder: path } });
      toast(m.folders_rescan_started({ name }));
    } catch (e) {
      if (e instanceof ApiError && e.status === 409) toast(m.scan_running());
      else if (!(e instanceof ApiError && e.status === 403))
        toast(m.folders_rescan_failed({ name }));
    }
    await queryClient.invalidateQueries({ queryKey: scanKey });
  }
</script>

<div class="actions">
  {#if playable}
    <Button
      variant="primary"
      icon="play"
      label={m.folders_play_label({ name })}
      onclick={() => withTracks((all) => appPlayer().play(all))}
    >
      {m.folders_play()}
    </Button>
    <Button
      variant="secondary"
      icon="plus"
      label={m.folders_enqueue_label({ name })}
      onclick={() => withTracks((all) => appPlayer().add(all, name))}
    >
      {m.folders_enqueue()}
    </Button>
  {/if}
  {#if canScan}
    <Button variant="secondary" icon="refresh" onclick={() => void rescan()}>
      {m.folders_rescan()}
    </Button>
  {/if}
  {#if albumId != null}
    <a class="btn btn-secondary" href={resolve('/(app)/albums/[id]', { id: String(albumId) })}>
      {m.folders_open_album()}
    </a>
  {/if}
</div>

<style>
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }

  .actions :global(.btn) {
    padding-inline: 16px;
    min-height: 40px;
    font-size: var(--font-size-md);
    white-space: normal;
  }

  a {
    text-decoration: none;
  }
</style>
