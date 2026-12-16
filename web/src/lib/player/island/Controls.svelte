<script lang="ts">
  import Icon from '../../components/Icon.svelte';
  import { m } from '../../paraglide/messages';
  import type { Player } from '../player.svelte';
  import Volume from './Volume.svelte';

  /** The controls and the volume of the full player. */
  let { player }: { player: Player } = $props();

  const queue = $derived(player.queue);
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

<Volume {player} />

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
</style>
