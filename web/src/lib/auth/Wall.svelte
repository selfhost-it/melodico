<script lang="ts">
  import { madeUpCover, wallLayout } from './covers';

  // Decorative covers drawn by the browser. The setup uses a fainter backdrop.
  let { backdrop = false }: { backdrop?: boolean } = $props();
  let innerWidth = $state(window.innerWidth);
  let innerHeight = $state(window.innerHeight);
  let wallWidth = $state(0);
  const layout = $derived(wallLayout(wallWidth || innerWidth, innerHeight, innerWidth <= 600));

  // The backdrop repeats the 30 covers to fill its 8 columns.
  const covers = $derived(
    Array.from({ length: backdrop ? 60 : layout.count }, (_, n) => {
      const i = backdrop ? n % 30 : n;
      return madeUpCover((i * 7) % 16, (i * 5) % 6);
    })
  );
</script>

<svelte:window bind:innerWidth bind:innerHeight />

<div class="wall" class:backdrop aria-hidden="true" bind:clientWidth={wallWidth}>
  <div
    class="covers"
    style:--grid-inset-x={`${layout.insetX}px`}
    style:--grid-inset-y={`${layout.insetY}px`}
    style:--wall-height={`${layout.wallHeight}px`}
    style:--grid-gap={`${layout.gap}px`}
    style:--grid-columns={layout.columns}
  >
    {#each covers as cover, i (i)}
      <span class="cover" style:background={cover.bg}>
        <span style={cover.first}></span><span style={cover.second}></span>
      </span>
    {/each}
  </div>
  <div class="shade"></div>
</div>

<style>
  .wall {
    position: fixed;
    inset: 0;
    overflow: hidden;
  }

  .covers {
    position: absolute;
    inset: -80px -60px;
    display: grid;
    opacity: 0.5;
    transform: rotate(-8deg);
    animation: drift 40s linear infinite alternate;
  }

  .wall:not(.backdrop) .covers {
    inset: calc(-1 * var(--grid-inset-y)) calc(-1 * var(--grid-inset-x)) auto;
    grid-template-columns: repeat(var(--grid-columns), minmax(0, 1fr));
    gap: var(--grid-gap);
    transform-origin: center calc(var(--wall-height) / 2 + var(--grid-inset-y));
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
    background: radial-gradient(
      ellipse 60% 70% at 50% 50%,
      rgba(11, 11, 15, 0.55),
      rgba(11, 11, 15, 0.92)
    );
  }

  .backdrop .covers {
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

  @media (max-width: 600px) {
    .wall:not(.backdrop) {
      position: absolute;
      inset: 0 0 auto;
      height: 200px;
    }

    .wall:not(.backdrop) .covers {
      transform: rotate(-8deg) translateY(-30px);
    }

    .wall:not(.backdrop) .shade {
      background: linear-gradient(180deg, rgba(11, 11, 15, 0.2), var(--bg) 200px);
    }
  }
</style>
