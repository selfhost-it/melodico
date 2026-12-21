<script lang="ts">
  import { m } from '../../paraglide/messages';
  import { albumCover } from '../../home/home';
  import Cover from '../../components/Cover.svelte';
  import Button from '../../components/Button.svelte';
  import Icon from '../../components/Icon.svelte';
  import { coverImageUrl, type CoverImage, type Panel } from '../cover';
  import { caption, type Kind } from './panel';
  let {
    id,
    name,
    src,
    image,
    collage,
    current,
    busy,
    generating,
    uploading,
    now,
    upload,
    chooseFile
  }: {
    id: number;
    name: string;
    src: Kind;
    image?: CoverImage;
    collage: Panel['collage'];
    current: boolean;
    busy: boolean;
    generating: boolean;
    uploading: boolean;
    now: Date;
    upload: (file?: File) => void;
    chooseFile: () => void;
  } = $props();
  function drop(e: DragEvent) {
    e.preventDefault();
    if (!busy) upload(e.dataTransfer?.files[0]);
  }
</script>

<div class="preview" class:empty={src === 'upload' && !image} aria-busy={uploading || generating}>
  {#if generating}
    <div class="center creating">{m.cover_generating()}</div>
  {:else if src === 'auto'}
    <div
      class="albums"
      class:four={collage.length >= 4}
      role="img"
      aria-label={m.cover_preview_auto()}
    >
      {#if collage.length >= 4}
        {#each collage.slice(0, 4) as album (album.album_id)}
          <img src={albumCover(album.album_id, album.hash, 256)} alt="" />
        {/each}
      {:else if collage.length}
        <img src={albumCover(collage[0].album_id, collage[0].hash, 512)} alt="" />
      {:else}
        <Cover seed={name} />
      {/if}
    </div>
  {:else if image}
    <img
      src={coverImageUrl(id, image, 512)}
      alt={src === 'ai' ? m.cover_preview_generated() : m.cover_preview_uploaded()}
    />
  {:else if src === 'upload'}
    <div
      class="center"
      role="group"
      aria-label={m.cover_drop()}
      ondragover={(e) => e.preventDefault()}
      ondrop={drop}
    >
      <span class="upload"><Icon name="upload" /></span>
      <span>{m.cover_drop()}<br />{m.cover_drop_formats()}</span>
      <Button disabled={busy} onclick={chooseFile}>{m.cover_pick_file()}</Button>
    </div>
  {:else}
    <div class="center">
      <span>{m.cover_preview_ai_empty()}<br />{m.cover_preview_ai_empty_hint()}</span>
    </div>
  {/if}
  {#if current}<span class="current">{m.cover_in_use_now()}</span>{/if}
</div>
<p aria-live="polite">{generating ? m.cover_caption_creating() : caption(src, image, now)}</p>

<style>
  .preview {
    box-sizing: border-box;
    position: relative;
    width: 100%;
    aspect-ratio: 1;
    border-radius: 16px;
    overflow: hidden;
    background: #101015;
    box-shadow: 0 20px 50px rgba(0, 0, 0, 0.45);
  }
  @media (max-width: 540px) {
    .preview {
      max-width: max(240px, 35svh);
      align-self: center;
    }
  }
  .empty {
    border: 1px solid rgba(255, 255, 255, 0.22);
  }
  .albums,
  .center {
    position: absolute;
    inset: 0;
  }
  .four {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    grid-template-rows: repeat(2, minmax(0, 1fr));
  }
  img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .center {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    text-align: center;
    padding: 16px;
    gap: 10px;
    color: var(--text-muted);
    font-size: 13px;
  }
  .upload {
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    background: rgba(255, 255, 255, 0.06);
    border-radius: 50%;
  }
  .center :global(.btn) {
    min-height: 40px;
    border: 1px solid rgba(255, 255, 255, 0.22);
  }
  .current {
    position: absolute;
    left: 12px;
    top: 12px;
    display: inline-flex;
    align-items: center;
    height: 24px;
    padding: 0 10px;
    border-radius: 999px;
    font-size: 12px;
    font-weight: 700;
    background: rgba(11, 11, 15, 0.75);
  }
  p {
    margin: 0;
    text-align: center;
    font-size: 12px;
    color: var(--text-subtle);
    position: relative;
  }
</style>
