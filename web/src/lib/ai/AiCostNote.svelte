<script lang="ts">
  import { m } from '../paraglide/messages';

  /**
   * The note on the costs of the AI: beside every AI button and every tick of the costs.
   * `id` lets a control point at it with `aria-describedby`.
   */
  let { id }: { id?: string } = $props();
</script>

<p {id} class="note">{m.ai_cost_note()}</p>

<style>
  .note {
    margin: 0;
    color: var(--text-muted);
    font-size: var(--font-size-sm);
  }
</style>
