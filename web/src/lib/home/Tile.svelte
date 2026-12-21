<script lang="ts">
  import type { Snippet } from 'svelte';

  /** A labelled panel. A CSS image in glow lights the panel from behind. */
  let {
    label,
    compact = false,
    summary,
    glow,
    aside,
    children
  }: {
    label: string;
    compact?: boolean;
    summary?: Snippet;
    glow?: string;
    aside?: Snippet;
    children: Snippet;
  } = $props();
  const id = $props.id();
</script>

<section
  class="tile"
  aria-labelledby={id}
  class:compact
  class:summary
  style:--glow={glow}
  class:lit={glow}
>
  <div class="head">
    <div>
      <h2 {id}>{label}</h2>
      {@render summary?.()}
    </div>
    {@render aside?.()}
  </div>
  {@render children()}
</section>

<style>
  .tile {
    container: tile / inline-size;
    position: relative;
    isolation: isolate;
    display: flex;
    flex-direction: column;
    gap: var(--space-4);

    box-sizing: border-box;
    min-width: 0;
    overflow: hidden;
    padding: var(--space-6);
    border: 1px solid var(--white-07);
    border-radius: var(--radius-dialog);
    background: var(--surface-raised);
    transition: border-color 0.2s ease;
  }

  .compact {
    padding: 22px 24px;
    gap: 14px;
  }
  .tile:hover {
    border-color: var(--white-14);
  }

  /*
   * The color of the item, faded out from a corner under a dark veil that keeps the text readable.
   * The design blurs a layer of it (blur(90px)); layers of background give the same soft glow, as a
   * translucent, masked layer made WebKit take 1.5 GB to paint the Home on a CI machine.
   */
  .lit {
    background:
      linear-gradient(rgb(12 12 16 / 0.7), rgb(12 12 16 / 0.7)),
      radial-gradient(ellipse at 20% 20%, transparent, var(--surface-raised) 80%),
      var(--glow) var(--surface-raised);
  }

  .head {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: var(--space-3);
  }

  h2 {
    margin: 0;
    color: var(--text-muted);
    font-family: var(--font-ui);
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: var(--tracking-label);
    text-transform: uppercase;
  }

  .lit h2 {
    color: var(--text-2);
  }

  .summary {
    justify-content: space-between;
  }
  .summary .head {
    align-items: flex-end;
  }
  .summary h2,
  .tile:not(.lit) h2 {
    letter-spacing: 0.14em;
  }
</style>
