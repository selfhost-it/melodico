<script lang="ts">
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import type { Snippet } from 'svelte';
  import { api, keys, queryClient } from '../api';
  import Chip from '../components/Chip.svelte';
  import { toast } from '../components/toast.svelte';
  import { m } from '../paraglide/messages';
  import { getLocale } from '../paraglide/runtime';
  import { editPlaylist, failed } from '../playlists/edit';
  import type { Playlist } from '../playlists/queries';
  import { Editor } from './editor.svelte';
  import EditorHead from './EditorHead.svelte';
  import PreviewTracks from './PreviewTracks.svelte';
  import { artistNamesQuery, genresQuery, librarySummaryQuery, previewQuery } from './queries';
  import { presets } from './rules';
  import RulesPanel from './RulesPanel.svelte';
  import Selected from './Selected.svelte';

  /**
   * The editor of a smart playlist: a new one from a preset, or the rules of
   * `playlist`. The preview follows each change of the rules. `describe` fills the space at the top.
   */
  let { playlist, describe }: { playlist?: Playlist; describe?: Snippet } = $props();

  const PRESET_LABEL: Record<string, () => string> = {
    electronic: m.smart_preset_electronic,
    never: m.smart_preset_never,
    month: m.smart_preset_month,
    hires: m.smart_preset_hires,
    short: m.smart_preset_short
  };

  // svelte-ignore state_referenced_locally
  const editor = new Editor(playlist?.smart ?? undefined, playlist?.name);
  const genres = genresQuery();
  const artists = artistNamesQuery();
  const library = librarySummaryQuery();
  const choices = $derived(presets(genres.data ?? []));
  // A new playlist starts from the first preset, once the genres are known.
  // svelte-ignore state_referenced_locally
  let started = !!playlist;
  $effect(() => {
    if (started || !genres.data) return;
    started = true;
    editor.pick(choices[0]);
  });

  let shown = $state(40);
  // The rules the preview has: those of the editor, 250 ms after the last change.
  const sending = () => ({
    rules: JSON.stringify(editor.rules),
    keys: editor.rows.map((r) => r.key)
  });
  let sent = $state(sending());
  $effect(() => {
    const next = sending();
    const timer = setTimeout(() => (sent = next), 250);
    return () => clearTimeout(timer);
  });
  const preview = previewQuery(
    () => sent,
    () => shown,
    () => playlist?.id
  );
  // The count of each rule by the key of its row: the answer may be for rules since removed.
  const hits = $derived(
    new Map(preview.data?.keys.map((k, i): [number, number] => [k, preview.data!.hits[i]]))
  );

  type Named = { id: number; name: string };
  /** The choices of `list`, and those of the rules it lacks: a genre or an artist without tracks now. */
  const named = (list: Named[] = [], ruled: Named[] = []) => [
    ...list.map(({ id, name }) => ({ id, name })),
    ...ruled.filter(({ id }) => !list.some((x) => x.id === id))
  ];
  const suggested = $derived.by(() => {
    // A preset names the playlist after itself, except the one the rules name better.
    if (editor.preset && editor.preset !== 'electronic') return PRESET_LABEL[editor.preset]();
    const name = preview.data?.name;
    return name ? (getLocale() === 'en' ? name.en : name.it) : m.page_playlist_new_smart();
  });
  const title = $derived(playlist ? m.page_playlist_rules() : m.page_playlist_new_smart());

  let saving = $state(false);

  async function save() {
    const name = editor.name ?? suggested;
    const smart = editor.rules;
    saving = true;
    try {
      let id = playlist?.id;
      if (id === undefined) {
        const { data } = await api.POST('/api/playlists', { body: { name, smart } });
        id = data!.id;
      } else {
        await editPlaylist(id, { name, smart });
      }
      const path = { params: { path: { id }, query: { limit: 1 } } };
      const count = (await api.GET('/api/playlists/{id}', path)).data?.track_count ?? 0;
      await queryClient.invalidateQueries({ queryKey: keys.playlists });
      toast(m.smart_saved({ name, count }));
      await goto(resolve('/(app)/playlists/[id]', { id: String(id) }));
    } catch (e) {
      failed(e);
    } finally {
      saving = false;
    }
  }

  function cancel() {
    void goto(
      playlist
        ? resolve('/(app)/playlists/[id]', { id: String(playlist.id) })
        : resolve('/(app)/playlists')
    );
  }
</script>

{#if describe}<div class="describe">{@render describe()}</div>{/if}
<EditorHead {editor} {title} {suggested} />
{#if !playlist}
  <div class="presets" role="group" aria-label={m.smart_presets()}>
    {#each choices as preset (preset.key)}
      <Chip pressed={editor.preset === preset.key} onclick={() => editor.pick(preset)}>
        {PRESET_LABEL[preset.key]()}
      </Chip>
    {/each}
  </div>
{/if}
<div class="layout">
  <RulesPanel
    {editor}
    {hits}
    genres={named(genres.data, playlist?.rule_genres)}
    artists={named(artists.data, playlist?.rule_artists)}
  />
  <Selected
    preview={preview.data}
    library={library.data?.tracks}
    limit={editor.rules.limit ?? null}
    {saving}
    onsave={() => void save()}
    oncancel={cancel}
  />
</div>
<PreviewTracks
  preview={preview.data}
  rules={editor.rules}
  {shown}
  failed={preview.isError}
  onmore={() => (shown += 40)}
/>

<style>
  .describe {
    margin-bottom: var(--space-6);
  }

  .presets {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    margin-bottom: var(--space-8);
  }

  .layout {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(240px, 300px);
    align-items: start;
    gap: var(--space-8);
    margin-bottom: var(--space-10);
  }

  @media (max-width: 960px) {
    .layout {
      grid-template-columns: minmax(0, 1fr);
    }
  }
</style>
