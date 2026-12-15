<script lang="ts">
  import { placeholder } from '../../components/cover';

  /**
   * The record of the island: the cover as its label, turning while the music plays. It
   * stops in pause, and with "riduci movimento" app.css turns the animation off.
   */
  let {
    src,
    seed,
    size,
    label = 1,
    spinning
  }: {
    src?: string;
    seed: string;
    size: number;
    /** The share of the record the cover covers: 1 for the small island, less to show the grooves. */
    label?: number;
    spinning: boolean;
  } = $props();

  let failed: string | undefined = $state();
</script>

<span
  class="vinyl"
  class:spinning
  style:--size="{size}px"
  style:--label="{label * 100}%"
  aria-hidden="true"
>
  <span class="label" style:background={placeholder(seed)}>
    {#if src && src !== failed}
      <img {src} alt="" decoding="async" onerror={() => (failed = src)} />
    {/if}
  </span>
  <span class="hole"></span>
</span>

<style>
  .vinyl {
    position: relative;
    display: grid;
    flex: none;
    place-items: center;
    width: var(--size);
    height: var(--size);
    border-radius: 50%;
    background: repeating-radial-gradient(circle, #111 0 2px, #1c1c22 2px 3px);
    animation: spin 3.6s linear infinite;
    animation-play-state: paused;
  }

  .spinning {
    animation-play-state: running;
  }

  .label {
    width: var(--label);
    height: var(--label);
    border-radius: 50%;
    overflow: hidden;
  }

  img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .hole {
    position: absolute;
    width: 12%;
    height: 12%;
    border-radius: 50%;
    background: #000;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
