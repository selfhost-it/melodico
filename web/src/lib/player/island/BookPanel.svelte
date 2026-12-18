<script lang="ts">
  import { resolve } from '$app/paths';
  import BookControls from '../../audiobooks/BookControls.svelte';
  import Chapters from '../../audiobooks/Chapters.svelte';
  import { clock, countdown, cover } from '../../audiobooks/format';
  import { appBook } from '../../audiobooks/player.svelte';
  import Cover from '../../components/Cover.svelte';
  import Slider from '../../components/Slider.svelte';
  import { m } from '../../paraglide/messages';
  import type { Player } from '../player.svelte';
  import PanelFrame from './PanelFrame.svelte';
  import Volume from './Volume.svelte';

  let { player, onclose }: { player: Player; onclose: () => void } = $props();
  const source = appBook();
  const detail = $derived(source.detail);
  const chapter = $derived(source.chapter);
  let held = $state<number | null>(null);
</script>

{#if detail && chapter}
  {@const book = detail.book}
  {@const length = chapter.end_ms - chapter.start_ms}
  {@const elapsed = Math.max(0, source.position - chapter.start_ms)}
  <PanelFrame label={m.player_label()} title={chapter.title} {onclose}>
    {#snippet art()}
      <div class="art"><Cover src={cover(book, 256)} seed={book.title} /></div>
    {/snippet}
    {#snippet status()}
      {source.playing ? m.player_playing() : m.player_paused()} ·
      {m.book_player_chapter({ n: chapter.idx + 1, total: book.chapter_count })}
    {/snippet}
    {#snippet details()}
      <p>
        <a href={resolve('/(app)/audiobooks/[id]', { id: String(book.id) })}>{book.title}</a>
        {#if book.authors.length}
          · {book.authors.join(', ')}{/if}
      </p>
    {/snippet}

    {#key chapter}
      <div class="time num">
        <span>{clock(held ?? elapsed)}</span>
        <Slider
          bind:value={() => (held ?? elapsed) / 1000, (v) => (held = v * 1000)}
          max={Math.max(1, length / 1000)}
          label={m.player_progress()}
          valueText={(v) =>
            m.player_position({ position: clock(v * 1000), duration: clock(length) })}
          onchange={(v) => {
            held = null;
            source.seek(chapter.start_ms + Math.min(length, v * 1000));
          }}
        />
        <span>{countdown(length - (held ?? elapsed), source.speed)}</span>
      </div>
    {/key}
    <BookControls {detail} />
    <Volume {player} />
    <button
      class="btn btn-secondary"
      type="button"
      onclick={() => {
        onclose();
        void source.stop();
      }}
    >
      {player.queue.current ? m.book_player_music() : m.book_player_exit()}
    </button>
    <h2>{m.book_player_chapters()}</h2>
    <Chapters {detail} compact />
  </PanelFrame>
{/if}

<style>
  .art {
    flex: none;
    width: 112px;
  }
  p {
    margin: 6px 0 0;
    color: var(--text-3);
    font-size: var(--font-size-md);
    overflow-wrap: anywhere;
  }
  a {
    color: inherit;
    font-weight: 600;
  }
  .time {
    display: flex;
    align-items: center;
    gap: 12px;
    color: var(--text-muted);
    font-size: var(--font-size-xs);
  }
  h2 {
    margin: 0;
    font-size: var(--font-size-md);
  }
  @media (max-width: 600px) {
    .art {
      width: 80px;
    }
  }
</style>
