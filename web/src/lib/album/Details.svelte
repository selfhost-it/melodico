<script lang="ts">
  import { can } from '../actions/actions';
  import FactList from '../components/FactList.svelte';
  import { formatDuration } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import { meQuery } from '../shell/session';
  import { formatAverage, formatOf, type Album } from './album';

  /** "Dettagli" of the album page: format, total length, the ratings of the user and the folder. */
  let { album }: { album: Album } = $props();

  const me = meQuery();
  const ratings = $derived(can(me.data).contribute);
</script>

<FactList
  id="album-details"
  facts={[
    [m.album_format(), album.format ? formatOf(album.format) : '–'],
    [m.album_total_length(), formatDuration(album.duration_ms / 1000)],
    [
      m.album_rated(),
      ratings ? m.album_rated_value({ rated: album.rated_count, count: album.track_count }) : null
    ],
    [m.album_track_average(), ratings ? formatAverage(album.track_rating) : null],
    [m.album_folder(), album.folder]
  ]}
/>
