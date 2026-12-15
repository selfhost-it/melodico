<script lang="ts">
  /**
   * A 1-5 rating: five toggle buttons, so Tab reaches each star and Enter or Space sets it. Pressing the
   * current value again clears the rating (0). Hovering previews a value.
   */
  let {
    value = $bindable(0),
    label,
    starLabel,
    size = 28,
    tabindex,
    onchange
  }: {
    value?: number;
    /** The name of the group, such as "Voto dell'album". */
    label: string;
    /** The name of each star, such as n => `${n} stelle`. */
    starLabel: (n: number) => string;
    size?: number;
    /** The tab stop of each star, for a row of a virtual list (roving tabindex). */
    tabindex?: number;
    onchange?: (value: number) => void;
  } = $props();

  function set(n: number) {
    value = n === value ? 0 : n;
    onchange?.(value);
  }
</script>

<!-- Each star is its button, drawn by CSS: a long table shows five in each row. -->
<div role="group" aria-label={label} class="stars" style:--star-size="{size}px">
  {#each [1, 2, 3, 4, 5] as n (n)}
    <button
      type="button"
      class="star"
      class:on={n <= value}
      aria-label={starLabel(n)}
      aria-pressed={n === value}
      {tabindex}
      onclick={() => set(n)}
    ></button>
  {/each}
</div>

<style>
  .stars {
    display: inline-flex;
    align-items: center;
  }

  .star {
    display: grid;
    place-items: center;
    min-width: var(--control-height);
    min-height: var(--control-height);
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--icon-off);
    cursor: pointer;
    transition: transform 0.12s ease;
  }

  .star::before {
    content: '';
    width: var(--star-size);
    height: var(--star-size);
    background: currentColor;
    mask: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24'%3E%3Cpath d='M12 3.5l2.6 5.3 5.9.9-4.3 4.1 1 5.8L12 16.9l-5.2 2.7 1-5.8-4.3-4.1 5.9-.9z'/%3E%3C/svg%3E")
      center / contain no-repeat;
  }

  @media (forced-colors: active) {
    .star::before {
      background: ButtonText;
      forced-color-adjust: none;
    }

    .star.on::before {
      background: Highlight;
    }
  }

  .star.on,
  .stars:hover .star {
    color: var(--accent);
  }

  /* The hovered star and those before it light up; the ones after it go dark. */
  .stars .star:hover ~ .star {
    color: var(--icon-off);
  }

  .star:hover {
    transform: scale(1.18);
  }
</style>
