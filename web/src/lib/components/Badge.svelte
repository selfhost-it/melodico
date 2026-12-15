<script lang="ts">
  import type { Snippet } from 'svelte';

  /** A small outlined label, such as "SMART" next to a smart playlist. */
  let { children }: { children: Snippet } = $props();
</script>

<span class="badge">{@render children()}</span>

<style>
  .badge {
    display: inline-block;
    padding: 1px 7px;
    border: 1px solid var(--white-18);
    border-radius: var(--radius-full);
    color: var(--text-muted);
    font-size: 0.625rem;
    font-weight: 600;
    letter-spacing: 0.06em;
    line-height: 1.5;
  }
</style>
