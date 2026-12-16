<script lang="ts">
  import { Popover } from 'bits-ui';
  import type { Snippet } from 'svelte';

  /** Content anchored to a control: Enter opens it, Escape or a click outside closes it. */
  let {
    label,
    align = 'center',
    trigger,
    children
  }: {
    /** The accessible name of the popover. */
    label: string;
    /** The side of the control it lines up with. */
    align?: 'start' | 'center' | 'end';
    trigger: Snippet<[Record<string, unknown>]>;
    children: Snippet;
  } = $props();
</script>

<Popover.Root>
  <Popover.Trigger>
    {#snippet child({ props })}{@render trigger(props)}{/snippet}
  </Popover.Trigger>
  <Popover.Portal>
    <Popover.Content class="popover" sideOffset={8} {align} aria-label={label}>
      {@render children()}
    </Popover.Content>
  </Popover.Portal>
</Popover.Root>
