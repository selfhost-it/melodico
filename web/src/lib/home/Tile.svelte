<script lang="ts">
  import type { Snippet } from 'svelte';

  /**
   * A tile of the bento grid of the Home: its label as a small heading, `aside` at the right of
   * it, then the content. `span` columns of 12 and `rows` rows; one column when the grid, the
   * container `bento`, is under 900 px: its width, not the window's, so a tablet held either way gets
   * one column. The tile is the container `tile` of its content. `glow`, a CSS image such as a gradient
   * (a plain color would make the background invalid), lights the tile from behind, as the featured,
   * radio and audiobook tiles of the design.
   */
  let {
    label,
    span,
    rows = 1,
    glow,
    aside,
    children
  }: {
    label: string;
    span: number;
    rows?: number;
    glow?: string;
    aside?: Snippet;
    children: Snippet;
  } = $props();
  const id = $props.id();
</script>

<section
  class="tile"
  aria-labelledby={id}
  style:--span={span}
  style:--rows={rows}
  style:--glow={glow}
  class:lit={glow}
>
  <div class="head">
    <h2 {id}>{label}</h2>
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
    grid-column: span var(--span);
    grid-row: span var(--rows);
    box-sizing: border-box;
    min-width: 0;
    overflow: hidden;
    padding: var(--space-6);
    border: 1px solid var(--white-07);
    border-radius: var(--radius-dialog);
    background: var(--surface-raised);
    transition: border-color 0.2s ease;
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

  @container bento (max-width: 900px) {
    .tile {
      grid-column: 1 / -1;
      grid-row: auto;
    }
  }
</style>
