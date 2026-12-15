<script lang="ts">
  import Toaster from '../../../lib/components/Toaster.svelte';
  import Basics from './Basics.svelte';
  import Feedback from './Feedback.svelte';
  import Forms from './Forms.svelte';
  import Overlays from './Overlays.svelte';

  // The components of the app with every variant, for development and the Playwright tests.
  const accents = ['lime', 'orange', 'periwinkle', 'teal'];
  let accent = $state('lime');

  $effect(() => {
    document.documentElement.dataset.accent = accent;
    return () => delete document.documentElement.dataset.accent;
  });
</script>

<main lang="en">
  <header>
    <h1>Components</h1>
    <div role="group" aria-label="Accent" class="accents">
      {#each accents as a (a)}
        <button
          type="button"
          class="btn btn-ghost"
          aria-pressed={accent === a}
          onclick={() => (accent = a)}
        >
          <span class="swatch" style:background="var(--accent-{a})"></span>{a}
        </button>
      {/each}
    </div>
  </header>
  <Basics />
  <Overlays />
  <Forms />
  <Feedback />
  <Toaster dismissLabel="Dismiss" />
</main>

<style>
  main {
    display: flex;
    flex-direction: column;
    gap: var(--space-10);
    max-width: 1100px;
    margin: 0 auto;
    padding: var(--space-8) var(--space-10) 160px;
  }

  header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-4);
  }

  h1 {
    margin: 0;
    font-size: var(--font-size-h1);
  }

  .accents {
    display: flex;
    gap: var(--space-1);
  }

  .accents [aria-pressed='true'] {
    background: var(--white-14);
    color: var(--text-strong);
  }

  .swatch {
    width: 12px;
    height: 12px;
    border-radius: 50%;
  }

  main :global(section) {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  main :global(h2) {
    margin: 0;
    font-size: var(--font-size-h2);
  }

  main :global(.row) {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-3);
  }
</style>
