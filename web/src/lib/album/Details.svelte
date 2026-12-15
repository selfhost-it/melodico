<script lang="ts">
  import { can } from '../actions/actions';
  import { formatDuration } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import { meQuery } from '../shell/session';
  import { formatAverage, formatOf, type Album } from './album';

  /** "Dettagli" of the album page: format, total length, the ratings of the user and the folder. */
  let { album }: { album: Album } = $props();

  const me = meQuery();
</script>

<section aria-labelledby="album-details">
  <h2 id="album-details">{m.album_details()}</h2>
  <dl>
    <div>
      <dt>{m.album_format()}</dt>
      <dd>{album.format ? formatOf(album.format) : '–'}</dd>
    </div>
    <div>
      <dt>{m.album_total_length()}</dt>
      <dd>{formatDuration(album.duration_ms / 1000)}</dd>
    </div>
    {#if can(me.data).contribute}
      <div>
        <dt>{m.album_rated()}</dt>
        <dd>{m.album_rated_value({ rated: album.rated_count, count: album.track_count })}</dd>
      </div>
      <div>
        <dt>{m.album_track_average()}</dt>
        <dd>{formatAverage(album.track_rating)}</dd>
      </div>
    {/if}
    <div>
      <dt>{m.album_folder()}</dt>
      <dd class="path">{album.folder}</dd>
    </div>
  </dl>
</section>

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  h2 {
    margin: 0;
    font-family: var(--font-display);
    font-size: 1.375rem;
    line-height: 1;
    font-weight: 700;
    letter-spacing: var(--tracking-display);
  }

  dl {
    margin: 0;
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(220px, 100%), 1fr));
    column-gap: var(--space-6);
    border-top: 1px solid var(--white-14);
  }

  dl > div {
    min-width: 0;
    padding: 14px 0;
    border-bottom: 1px solid var(--white-08);
  }

  dt {
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: var(--tracking-label);
    text-transform: uppercase;
    color: var(--text-subtle);
  }

  dd {
    margin: 6px 0 0;
    font-weight: 500;
  }

  .path {
    overflow-wrap: anywhere;
  }
</style>
