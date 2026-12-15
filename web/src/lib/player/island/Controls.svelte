<script lang="ts">
  import Icon from '../../components/Icon.svelte';
  import Slider from '../../components/Slider.svelte';
  import { m } from '../../paraglide/messages';
  import { getLocale } from '../../paraglide/runtime';
  import type { Player } from '../player.svelte';

  /** The controls and the volume of the full player. */
  let { player }: { player: Player } = $props();

  const engine = $derived(player.engine);
  const queue = $derived(player.queue);
  const percent = new Intl.NumberFormat(getLocale(), { style: 'percent' });
  const repeatNext = { off: 'all', all: 'one', one: 'off' } as const;
</script>

<div class="controls">
  <button
    type="button"
    class="btn btn-icon"
    aria-label={m.player_shuffle()}
    aria-pressed={queue.shuffle}
    onclick={() => player.setShuffle(!queue.shuffle)}
  >
    <Icon name="shuffle" size={18} />
  </button>
  <button
    type="button"
    class="btn btn-icon strong"
    aria-label={m.player_previous()}
    aria-keyshortcuts="Shift+ArrowLeft"
    onclick={() => player.previous()}
  >
    <Icon name="previous" />
  </button>
  <button
    type="button"
    class="btn btn-primary btn-icon play"
    aria-label={player.playing ? m.player_pause() : m.player_play()}
    aria-keyshortcuts="Space"
    onclick={() => player.toggle()}
  >
    <Icon name={player.playing ? 'pause' : 'play'} size={22} filled />
  </button>
  <button
    type="button"
    class="btn btn-icon strong"
    aria-label={m.player_next()}
    aria-keyshortcuts="Shift+ArrowRight"
    onclick={() => player.next()}
  >
    <Icon name="next" />
  </button>
  <button
    type="button"
    class="btn btn-icon repeat"
    aria-label={queue.repeat === 'one' ? m.player_repeat_one() : m.player_repeat()}
    aria-pressed={queue.repeat !== 'off'}
    onclick={() => player.setRepeat(repeatNext[queue.repeat])}
  >
    <Icon name="repeat" size={18} />
    {#if queue.repeat === 'one'}<span class="one" aria-hidden="true">1</span>{/if}
  </button>
</div>

<div class="volume">
  <button
    type="button"
    class="btn btn-icon"
    aria-label={m.player_mute()}
    aria-keyshortcuts="M"
    aria-pressed={engine.muted}
    onclick={() => engine.setMuted(!engine.muted)}
  >
    <Icon name={engine.muted ? 'volume-off' : 'volume'} size={18} />
  </button>
  <Slider
    bind:value={() => Math.round(engine.volume * 100), (v) => engine.setVolume(v / 100)}
    step={5}
    label={m.player_volume()}
    valueText={(v) => percent.format(v / 100)}
  />
</div>

<style>
  .controls {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .strong {
    color: var(--text);
  }

  [aria-pressed='true'] {
    color: var(--accent);
  }

  .repeat {
    position: relative;
  }

  .one {
    position: absolute;
    top: 6px;
    right: 6px;
    font-size: 9px;
    font-weight: 700;
  }

  .play {
    width: 56px;
    min-height: 56px;
    color: var(--on-accent);
  }

  .volume {
    display: flex;
    align-items: center;
    gap: 10px;
  }
</style>
