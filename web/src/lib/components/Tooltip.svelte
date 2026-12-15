<script lang="ts">
  import { Tooltip } from 'bits-ui';
  import type { Snippet } from 'svelte';

  /**
   * A short hint on hover and on keyboard focus; Escape hides it. It adds to the accessible name of the
   * trigger, never replaces it: an icon button still needs its own label.
   */
  let { text, trigger }: { text: string; trigger: Snippet<[Record<string, unknown>]> } = $props();
</script>

<Tooltip.Provider delayDuration={400}>
  <Tooltip.Root>
    <Tooltip.Trigger>
      {#snippet child({ props })}{@render trigger(props)}{/snippet}
    </Tooltip.Trigger>
    <Tooltip.Portal>
      <Tooltip.Content class="tooltip" role="tooltip" sideOffset={6}>{text}</Tooltip.Content>
    </Tooltip.Portal>
  </Tooltip.Root>
</Tooltip.Provider>
