<script lang="ts">
  import Button from '../components/Button.svelte';
  import { m } from '../paraglide/messages';
  import { pan, type View } from './geo';

  /**
   * The buttons of the map: the zoom, and an arrow on each side that moves the view by a third. A
   * button is off when there is nothing more to show its way. On a narrow map they stand below it.
   */
  let {
    view = $bindable(),
    max,
    world,
    onworld,
    onzoomin,
    onzoomout
  }: {
    view: View;
    /** The closest zoom. */
    max: number;
    /** The path is at the world. */
    world: boolean;
    onworld: () => void;
    onzoomin: () => void;
    onzoomout: () => void;
  } = $props();

  const whole = $derived(world && view.k === 1);
  const arrows = $derived(
    (
      [
        ['left', 'chevron-left', m.radio_pan_left(), -1, 0],
        ['right', 'chevron-right', m.radio_pan_right(), 1, 0],
        ['up', 'chevron-up', m.radio_pan_up(), 0, -1],
        ['down', 'chevron-down', m.radio_pan_down(), 0, 1]
      ] as const
    ).map(([side, icon, label, right, down]) => {
      const next = pan(view, right, down);
      // Half a unit of the drawing is not worth a step.
      const off = Math.abs(next.x - view.x) + Math.abs(next.y - view.y) < 0.5;
      return { side, icon, label, next, off };
    })
  );
</script>

<div class="controls">
  <div class="zoom" role="group" aria-label={m.radio_zoom_group()}>
    <Button
      variant="icon"
      icon="globe"
      label={m.radio_world_view()}
      title={m.radio_world_view()}
      disabled={whole}
      onclick={onworld}
    />
    <Button
      variant="icon"
      icon="plus"
      label={m.radio_zoom_in()}
      title={m.radio_zoom_in()}
      disabled={view.k >= max * 0.999}
      onclick={onzoomin}
    />
    <Button
      variant="icon"
      icon="minus"
      label={m.radio_zoom_out()}
      title={m.radio_zoom_out()}
      disabled={whole}
      onclick={onzoomout}
    />
  </div>
  <div class="arrows" role="group" aria-label={m.radio_pan_group()}>
    {#each arrows as a (a.side)}
      <Button
        variant="icon"
        icon={a.icon}
        class="pan-{a.side}"
        label={a.label}
        title={a.label}
        disabled={a.off}
        onclick={() => (view = a.next)}
      />
    {/each}
  </div>
</div>

<style>
  .controls :global(.btn) {
    border-color: var(--white-12);
    background: var(--surface-menu);
    color: var(--text);
  }

  .controls :global(.btn:hover:not(:disabled)) {
    background: var(--surface-high);
  }

  .zoom {
    position: absolute;
    top: var(--space-3);
    right: var(--space-3);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .zoom :global(.btn) {
    border-radius: var(--radius-xl);
  }

  .arrows :global(.btn) {
    position: absolute;
  }

  .arrows :global(.pan-left),
  .arrows :global(.pan-right) {
    top: 50%;
    left: var(--space-3);
    transform: translateY(-50%);
  }

  /* Below the zoom buttons, also on a low map. */
  .arrows :global(.pan-right) {
    top: max(50%, 192px);
    right: var(--space-3);
    left: auto;
  }

  .arrows :global(.pan-up),
  .arrows :global(.pan-down) {
    top: var(--space-3);
    left: 50%;
    transform: translateX(-50%);
  }

  .arrows :global(.pan-down) {
    top: auto;
    bottom: var(--space-3);
  }

  /* The container is the map (RadioMap): too low for the buttons on it, they would cover the places. */
  @container (max-width: 640px) {
    .controls {
      display: flex;
      flex-wrap: wrap;
      justify-content: space-between;
      /* One row on a phone 390 px wide. */
      gap: 6px 0;
      margin: var(--space-2);
    }

    .zoom,
    .arrows {
      position: static;
      display: flex;
      flex-direction: row;
      gap: 6px;
    }

    .arrows :global(.btn) {
      position: static;
      transform: none;
    }
  }
</style>
