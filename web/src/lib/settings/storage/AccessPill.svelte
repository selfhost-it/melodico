<script lang="ts">
  import type { RootCheck } from './access.svelte';
  import { labels, statusOf } from './status';
  let { check, active = true }: { check: RootCheck; active?: boolean } = $props();
  const state = $derived(statusOf(check));
</script>

<span
  role="status"
  class:problem={active &&
    ['blocked', 'missing', 'readonly', 'partial', 'unreadable'].includes(state)}
  class:ok={state === 'ok'}
>
  {labels[state]()}
</span>

<style>
  span {
    align-self: flex-start;
    padding: 3px 9px;
    background: var(--white-06);
    color: var(--text-muted);
    font-size: var(--font-size-xs);
    font-weight: 700;
    border-radius: var(--radius-full);
  }
  .ok {
    color: #a7f3d0;
    background: rgba(52, 211, 153, 0.15);
  }
  .problem {
    color: var(--danger-text);
    background: var(--danger-bg);
  }
</style>
