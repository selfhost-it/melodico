<script lang="ts">
  import type { Snippet } from 'svelte';
  import Icon from '../../components/Icon.svelte';
  import Slider from '../../components/Slider.svelte';
  import { numberFormat } from '../../i18n/format';
  import { m } from '../../paraglide/messages';
  import { getLocale } from '../../paraglide/runtime';
  import type { Player } from '../player.svelte';

  /** The volume of the player, also of the radio: mute and the slider, `children` at the end. */
  let { player, children }: { player: Player; children?: Snippet<[string]> } = $props();

  const engine = $derived(player.engine);
  const percent = (value: number) =>
    numberFormat(getLocale(), { style: 'percent' }).format(value / 100);
  const volume = $derived(engine.muted ? 0 : Math.round(engine.volume * 100));
</script>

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
    bind:value={() => volume, (value) => engine.setVolume(value / 100)}
    step={5}
    label={m.player_volume()}
    valueText={percent}
  />
  {@render children?.(percent(volume))}
</div>

<style>
  .volume {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .volume > :global(.btn-icon) {
    flex: none;
  }

  [aria-pressed='true'] {
    color: var(--accent);
  }
</style>
