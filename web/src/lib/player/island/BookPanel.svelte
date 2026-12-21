<script lang="ts">
  import { resolve } from '$app/paths';
  import BookControls from '../../audiobooks/BookControls.svelte';
  import { formatOf } from '../../album/album';
  import BookChapters from './BookChapters.svelte';
  import { clock, countdown, cover } from '../../audiobooks/format';
  import { appBook } from '../../audiobooks/player.svelte';
  import Cover from '../../components/Cover.svelte';
  import Slider from '../../components/Slider.svelte';
  import { m } from '../../paraglide/messages';
  import type { Player } from '../player.svelte';
  import PanelFrame from './PanelFrame.svelte';
  import Volume from './Volume.svelte';

  let {
    phase,
    player,
    onclose,
    onexit
  }: { phase: 'in' | 'out'; player: Player; onclose: () => void; onexit: () => void } = $props();
  const source = appBook();
  const detail = $derived(source.detail);
  const chapter = $derived(source.chapter);
  let held = $state<number | null>(null);
  $effect(() => {
    void chapter;
    held = null;
  });
</script>

{#if detail && chapter}
  {@const book = detail.book}
  {@const length = chapter.end_ms - chapter.start_ms}
  {@const elapsed = Math.max(0, source.position - chapter.start_ms)}
  {@const facts = [
    book.narrators.length ? m.book_narrated({ name: book.narrators.join(', ') }) : '',
    book.kind === 'm4b' && !book.format_summary?.match(/^M4[AB]\b/) ? 'M4B' : '',
    book.format_summary ? formatOf(book.format_summary) : ''
  ]
    .filter(Boolean)
    .join(' · ')}
  <PanelFrame
    image={cover(book, 256)}
    {phase}
    label={m.player_label()}
    title={chapter.title}
    {onclose}
  >
    {#snippet art()}
      <div class="art"><Cover src={cover(book, 256)} seed={book.title} ratio="5 / 7" /></div>
    {/snippet}
    {#snippet status()}
      {source.playing
        ? m.book_player_chapter({ n: chapter.idx + 1, total: book.chapter_count })
        : m.book_player_paused({ n: chapter.idx + 1 })}
    {/snippet}
    {#snippet details()}
      <p class="byline">
        <a href={resolve('/(app)/audiobooks/[id]', { id: String(book.id) })}>{book.title}</a>
        {#if book.authors.length}
          · {book.authors.join(', ')}{/if}
      </p>
      {#if facts}<p class="facts">{facts}</p>{/if}
    {/snippet}

    {#key chapter}
      <div class="time num">
        <span>{clock(held ?? elapsed)}</span>
        <Slider
          bind:value={() => (held ?? elapsed) / 1000, (v) => (held = v * 1000)}
          step={length < 10000 ? 0.1 : 1}
          max={Math.max(0.001, length / 1000)}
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
    <BookChapters {detail} idx={chapter.idx} {onexit} />
  </PanelFrame>
{/if}

<style>
  .art {
    flex: none;
    width: 80px;
  }
  .art :global(.cover) {
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-cover);
  }
  .byline {
    margin: 0 -4px -4px;
    padding: 4px;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    color: var(--text-3);
    font-size: var(--font-size-md);
  }
  a {
    color: inherit;
    font-weight: 700;
  }
  .facts {
    margin: 6px 0 0;
    color: var(--text-muted);
    font-size: var(--font-size-xs);
    overflow-wrap: anywhere;
  }
  .time {
    display: flex;
    align-items: center;
    gap: 10px;
    color: var(--text-muted);
    font-size: var(--font-size-xs);
    white-space: nowrap;
  }
  .time :global(.slider) {
    min-width: 0;
    height: 24px;
    margin: -4px 0;
  }
  .time :global(.slider-range) {
    background: var(--accent);
  }
  .time :global(.slider-thumb) {
    width: 12px;
    height: 12px;
    box-shadow: none;
  }
</style>
