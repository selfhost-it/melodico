<script lang="ts">
  import Icon from './Icon.svelte';

  /** The favorite toggle: a filled accent heart when pressed. */
  let {
    pressed = $bindable(false),
    label,
    tabindex,
    onchange
  }: {
    pressed?: boolean;
    label: string;
    /** For a row of a virtual list (roving tabindex). */
    tabindex?: number;
    onchange?: (pressed: boolean) => void;
  } = $props();
</script>

<button
  type="button"
  class="btn btn-icon heart"
  class:on={pressed}
  aria-label={label}
  aria-pressed={pressed}
  {tabindex}
  onclick={() => {
    pressed = !pressed;
    onchange?.(pressed);
  }}
>
  <Icon name="heart" size={18} filled={pressed} />
</button>

<style>
  .heart {
    color: var(--text-muted);
  }

  .heart.on {
    color: var(--accent);
  }
</style>
