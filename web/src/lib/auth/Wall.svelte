<script lang="ts">
  import Logo from '../shell/Logo.svelte';
  import { madeUpCover } from './covers';

  /**
   * The left half of the sign-in pages: a slowly drifting wall of made-up covers,
   * the logo of the app in the accent and the address of the server. With `backdrop`, the faint wall
   * behind the whole page of the setup, without logo. Decoration only: screen
   * readers skip it.
   */
  let { backdrop = false }: { backdrop?: boolean } = $props();

  // The backdrop repeats the 30 covers to fill its 8 columns.
  const covers = $derived(
    Array.from({ length: backdrop ? 60 : 30 }, (_, n) => {
      const i = n % 30;
      return madeUpCover((i * 7) % 16, (i * 5) % 6);
    })
  );
</script>

<div class="wall" class:backdrop aria-hidden="true">
  <div class="covers">
    {#each covers as cover, i (i)}
      <span class="cover" style:background={cover.bg}>
        <span style={cover.first}></span><span style={cover.second}></span>
      </span>
    {/each}
  </div>
  <div class="shade"></div>
  {#if !backdrop}
    <div class="name">
      <div class="app"><Logo flush /></div>
      <p class="host">{location.host}</p>
    </div>
  {/if}
</div>

<style>
  .wall {
    position: relative;
    flex: 1 1 640px;
    min-height: 100vh;
    overflow: hidden;
  }

  .covers {
    position: absolute;
    inset: -60px -40px;
    display: grid;
    grid-template-columns: repeat(5, 1fr);
    gap: 16px;
    opacity: 0.55;
    transform: rotate(-8deg);
    animation: drift 40s linear infinite alternate;
  }

  @keyframes drift {
    to {
      transform: rotate(-8deg) translateY(-120px);
    }
  }

  .cover {
    position: relative;
    aspect-ratio: 1;
    overflow: hidden;
    border-radius: var(--radius-2xl);
  }

  .cover span {
    position: absolute;
  }

  .shade {
    position: absolute;
    inset: 0;
    background:
      linear-gradient(90deg, rgba(11, 11, 15, 0.2) 0%, rgba(11, 11, 15, 0.55) 55%, var(--bg) 100%),
      linear-gradient(0deg, rgba(11, 11, 15, 0.85) 0%, rgba(11, 11, 15, 0) 45%);
  }

  .name {
    position: absolute;
    right: 56px;
    bottom: 56px;
    left: 56px;
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  p {
    margin: 0;
  }

  /* The logo takes the place of a 120 px name on the sign-in page. */
  .app {
    width: min(100%, 520px);
  }

  .app :global(svg) {
    width: 100%;
    height: auto;
  }

  .host {
    color: var(--text-3);
    font-size: var(--font-size-lg);
  }

  .backdrop {
    position: fixed;
    inset: 0;
    min-height: 0;
  }

  .backdrop .covers {
    inset: -80px -60px;
    grid-template-columns: repeat(8, 1fr);
    gap: 18px;
    opacity: 0.16;
  }

  .backdrop .shade {
    background: radial-gradient(
      70% 70% at 50% 45%,
      rgba(11, 11, 15, 0.92) 0%,
      rgba(11, 11, 15, 0.97) 55%,
      var(--bg) 100%
    );
  }

  @media (max-width: 900px) {
    .wall:not(.backdrop) {
      display: none;
    }
  }
</style>
