<script lang="ts">
  import { resolve } from '$app/paths';
  import { formatOf } from '../album/album';
  import { currentAlbum, nowOf, toggle } from '../albums/now';
  import { api, ApiError, queryClient } from '../api';
  import type { components } from '../api/schema';
  import { toast } from '../components/toast.svelte';
  import { formatRelative } from '../i18n/format';
  import { artistName } from '../i18n/names';
  import { m } from '../paraglide/messages';
  import { scanKey } from '../shell/session';
  import { albumCover } from './home';
  import BigCard from './BigCard.svelte';
  import CardB from './CardB.svelte';
  import Section from './Section.svelte';
  import Showcase from './Showcase.svelte';

  let {
    albums,
    newAlbums,
    canScan
  }: {
    albums: components['schemas']['HomeAlbum'][];
    newAlbums: number;
    canScan: boolean;
  } = $props();

  let scanning = false;
  async function scan() {
    if (scanning) return;
    scanning = true;
    try {
      await api.POST('/api/library/scan');
      toast(m.settings_scan_started());
    } catch (error) {
      if (error instanceof ApiError && error.code === 'job_running') toast(m.scan_running());
      else if (!(error instanceof ApiError && error.status === 403)) toast(m.action_failed());
    } finally {
      scanning = false;
      void queryClient.invalidateQueries({ queryKey: scanKey });
    }
  }
</script>

<Section title={m.home_added()} href={resolve('/(app)/albums')} more={m.home_see_all_albums()}>
  <Showcase large={albums.length > 0}>
    {#each albums as album, i (album.id)}
      {@const when = formatRelative(new Date(album.added_at * 1000))}
      {@const artist = artistName(album.artist) ?? ''}
      {@const at = nowOf(album.id, currentAlbum())}
      {@const props = {
        title: album.title,
        href: resolve('/(app)/albums/[id]', { id: String(album.id) }),
        src: albumCover(album.id, album.cover_hash, i === 0 ? 512 : 256),
        playing: at === 'playing',
        onplay: () => toggle({ ...album, kind: 'album' }, at)
      }}
      {#if i === 0}
        <BigCard
          color={album.dominant_color}
          {...props}
          label={i < newAlbums ? m.home_added_label_new({ when }) : m.home_added_label({ when })}
          details={[artist, album.genre, album.year, album.format && formatOf(album.format)]
            .filter(Boolean)
            .join(' · ')}
        />
      {:else}
        <CardB
          color={album.ambient_color}
          {...props}
          kind={i < newAlbums ? m.home_added_kind_new() : m.home_added_kind()}
          details={artist}
          when={m.home_added_when({ when })}
        />
      {/if}
    {/each}
    <CardB
      kind={m.home_added_kind()}
      title={m.home_added_all()}
      details={m.home_added_all_hint()}
      icon="grid"
      href={resolve('/(app)/albums')}
    />
    {#if canScan}
      <CardB
        kind={m.home_library_kind()}
        title={m.home_scan()}
        details={m.home_scan_hint()}
        icon="refresh"
        onclick={scan}
      />
    {/if}
  </Showcase>
</Section>
