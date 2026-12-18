<script lang="ts">
  import Icon from '../components/Icon.svelte';
  import { numberFormat } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import { getLocale } from '../paraglide/runtime';
  import { addBookmark } from './api';
  import { listen } from './listen.svelte';
  import { appBook, destination, speeds, type BookMove } from './player.svelte';
  import type { AudiobookDetail } from './types';

  /** Shared by the library and the expanded player. A preview only starts on an explicit action. */
  let {
    detail,
    large = false,
    playLabel,
    onmark
  }: {
    detail: AudiobookDetail;
    large?: boolean;
    playLabel?: string;
    onmark?: () => Promise<void>;
  } = $props();
  const player = appBook();
  const active = $derived(player.detail?.book.id === detail.book.id);
  const playing = $derived(active && player.playing);
  const position = $derived(active ? player.position : (detail.book.progress?.position_ms ?? 0));
  const rate = (speed: number) => numberFormat(getLocale(), {}).format(speed) + '×';

  function move(action: BookMove) {
    if (active) return player.move(action);
    const at = destination(detail, position, action);
    if (at !== undefined) player.play(detail, at);
  }
</script>

{#snippet skip(forward: boolean)}
  <button
    type="button"
    class="btn btn-icon skip"
    aria-label={forward ? m.book_player_forward() : m.book_player_back()}
    aria-keyshortcuts={forward ? 'ArrowRight' : 'ArrowLeft'}
    onclick={() => move(forward ? 'forward' : 'back')}
  >
    <svg width="26" height="26" viewBox="0 0 26 26" aria-hidden="true">
      <path
        d="M3 9A10.5 10.5 0 1 1 3 16M3 3v6h6"
        transform={forward ? 'translate(26) scale(-1 1)' : undefined}
        stroke="currentColor"
        stroke-width="1.7"
        fill="none"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
      <text x="13" y="17" text-anchor="middle" fill="currentColor" font-size="10" font-weight="700">
        {forward ? 30 : 15}
      </text>
    </svg>
  </button>
{/snippet}

<div class="transport" class:large>
  {@render skip(false)}
  <button
    type="button"
    class="btn btn-icon"
    aria-label={m.book_player_previous()}
    aria-keyshortcuts="Shift+ArrowLeft"
    disabled={position === 0}
    onclick={() => move('previous')}
  >
    <Icon name="previous" />
  </button>
  <button
    type="button"
    class="btn btn-primary btn-icon play"
    aria-label={playing ? m.player_pause() : (playLabel ?? m.player_play())}
    aria-keyshortcuts="Space"
    onclick={() => listen(detail.book.id)}
  >
    <Icon name={playing ? 'pause' : 'play'} size={22} filled />
  </button>
  <button
    type="button"
    class="btn btn-icon"
    aria-label={m.book_player_next()}
    aria-keyshortcuts="Shift+ArrowRight"
    disabled={destination(detail, position, 'next') === undefined}
    onclick={() => move('next')}
  >
    <Icon name="next" />
  </button>
  {@render skip(true)}
</div>
<div class="tools">
  <select
    class="btn btn-secondary num"
    aria-label={m.book_player_speed()}
    value={player.speed}
    onchange={(e) => player.setSpeed(Number(e.currentTarget.value))}
  >
    {#each speeds as speed (speed)}
      <option value={speed}>{rate(speed)}</option>
    {/each}
  </select>
  <button
    type="button"
    class="btn btn-secondary"
    onclick={() => (onmark ? onmark() : addBookmark(detail.book.id, position))}
  >
    <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
      <path
        d="M3 2h10v12L8 10l-5 4Z"
        fill="none"
        stroke="currentColor"
        stroke-width="1.5"
        stroke-linejoin="round"
      />
    </svg>
    {m.book_player_mark()}
  </button>
</div>

<style>
  .transport,
  .tools {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }
  .transport .btn {
    color: var(--text);
  }
  .transport .play {
    width: 56px;
    min-height: 56px;
    color: var(--on-accent);
  }
  .skip {
    width: 48px;
    min-height: 48px;
  }
  .tools {
    gap: 8px;
    flex-wrap: wrap;
  }
  .tools .btn {
    padding: 0 12px;
    border-color: var(--white-14);
    font-size: var(--font-size-md);
  }
  option {
    color: var(--text);
    background: var(--surface-raised);
  }
  @media (min-width: 600px) {
    .large .play {
      width: 64px;
      min-height: 64px;
    }
  }
</style>
