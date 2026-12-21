<script lang="ts">
  import Select from '../components/Select.svelte';
  import Icon from '../components/Icon.svelte';
  import { numberFormat } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import { getLocale } from '../paraglide/runtime';
  import { addBookmark } from './api';
  import { listen } from './listen.svelte';
  import { speeds } from './book-prefs';
  import { appBook } from './player.svelte';
  import { destination, type BookMove } from './navigation';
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

  const skips = $derived(player.preferences.skips);
  const options = $derived(speeds.map((speed) => ({ value: String(speed), label: rate(speed) })));

  function move(action: BookMove) {
    if (active) return player.move(action);
    const at = destination(detail, position, action, skips);
    if (at !== undefined) player.play(detail, at);
  }
</script>

{#snippet skip(forward: boolean)}
  {@const seconds = numberFormat(getLocale(), {}).format(forward ? skips.forward : skips.back)}
  <button
    type="button"
    class="btn btn-icon"
    aria-label={forward ? m.book_player_forward({ seconds }) : m.book_player_back({ seconds })}
    aria-keyshortcuts={forward ? 'ArrowRight' : 'ArrowLeft'}
    onclick={() => move(forward ? 'forward' : 'back')}
  >
    <svg width="22" height="22" viewBox="0 0 24 24" aria-hidden="true">
      <path
        d="M4 12a8 8 0 1 0 2.4-5.7M4 4v4h4"
        transform={forward ? 'translate(24) scale(-1 1)' : undefined}
        stroke="currentColor"
        stroke-width="1.7"
        fill="none"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
      <text
        x="12"
        y="15.2"
        text-anchor="middle"
        fill="currentColor"
        font-size="7.5"
        font-weight="700"
      >
        {seconds}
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
  <Select
    label={m.book_player_speed()}
    hideLabel
    items={options}
    bind:value={
      () => String(player.preferences.speedFor(detail.book)),
      (v) => player.setSpeed(Number(v), detail.book)
    }
  />
  <button
    type="button"
    class="btn btn-secondary"
    onclick={() => (onmark ? onmark() : addBookmark(detail, position))}
  >
    <Icon name="bookmark" size={14} />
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
    width: 44px;
    min-height: 44px;
    color: var(--text);
  }
  .transport .play {
    width: 56px;
    min-height: 56px;
    color: var(--on-accent);
  }
  .tools {
    gap: 8px;
    flex-wrap: wrap;
  }
  .tools :global(.btn) {
    gap: 6px;
    min-height: 34px;
    padding: 0 12px;
    border-color: var(--white-12);
    background: transparent;
    color: var(--text-2);
    font-size: var(--font-size-sm);
    font-weight: 600;
  }
  .tools :global(.select svg) {
    width: 14px;
    height: 14px;
  }
  @media (min-width: 600px) {
    .large .play {
      width: 64px;
      min-height: 64px;
    }
  }
</style>
