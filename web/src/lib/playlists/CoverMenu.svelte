<script lang="ts">
  import { ApiError, api, keys, queryClient } from '../api';
  import DropdownMenu from '../components/DropdownMenu.svelte';
  import type { MenuItem } from '../components/menu';
  import { toast } from '../components/toast.svelte';
  import { m } from '../paraglide/messages';
  import { coverFileOk, coverTypes, previousCover, restoreCollage, uploadCover } from './cover';
  import GenerateCover from './GenerateCover.svelte';

  /**
   * The cover menu of a playlist of the user: "Collage" goes back to the collage of its
   * albums, "Carica" uploads an image, "Genera copertina" asks the AI for one when `ai`,
   * "Copertina precedente" brings back the cover before the last change when `previous`.
   */
  let {
    id,
    kind,
    previous = false,
    ai = false
  }: { id: number; kind: string; previous?: boolean; ai?: boolean } = $props();

  let input: HTMLInputElement | undefined = $state();
  let generating = $state(false);

  async function change(send: () => Promise<void>) {
    try {
      await send();
      await queryClient.invalidateQueries({ queryKey: keys.playlists });
    } catch (e) {
      // A 403 has its toast already.
      if (e instanceof ApiError && e.status === 403) return;
      const invalid = e instanceof ApiError && (e.status === 422 || e.status === 413);
      toast(invalid ? m.playlist_cover_invalid() : m.playlist_cover_failed());
    }
  }

  async function picked() {
    const file = input?.files?.[0];
    if (input) input.value = '';
    if (!file) return;
    if (!coverFileOk(file)) {
      toast(m.playlist_cover_invalid());
      return;
    }
    await change(() => uploadCover(api, id, file));
  }

  // The note on the costs beside the AI; the dialog shows it in full.
  const generate: MenuItem = {
    label: m.cover_ai_title(),
    hint: m.ai_cost_short(),
    icon: 'smart',
    onSelect: () => (generating = true)
  };

  const items: MenuItem[] = $derived([
    {
      label: m.playlist_cover_collage(),
      icon: 'grid',
      disabled: kind === 'collage',
      onSelect: () => void change(() => restoreCollage(api, id))
    },
    { label: m.playlist_cover_upload(), icon: 'image', onSelect: () => input?.click() },
    ...(ai ? [generate] : []),
    {
      label: m.playlist_cover_previous(),
      icon: 'reset',
      disabled: !previous,
      onSelect: () => void change(() => previousCover(api, id))
    }
  ]);
</script>

<DropdownMenu label={m.playlist_cover_menu()} icon="image" {items} />
<input bind:this={input} type="file" accept={coverTypes.join(',')} hidden onchange={picked} />
{#if ai}<GenerateCover bind:open={generating} {id} />{/if}
