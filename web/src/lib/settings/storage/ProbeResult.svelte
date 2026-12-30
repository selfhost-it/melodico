<script lang="ts">
  import { m } from '../../paraglide/messages';
  import type { RootCheck } from './access.svelte';
  import { probeTime, reasonOf } from './status';

  let { check }: { check: RootCheck } = $props();
  const probe = $derived(check.report?.last_probe);
</script>

<span role="status">
  {#if check.testing}
    {m.storage_test_running()}
  {:else if probe}
    <strong>{probe.writable ? m.storage_test_ok() : m.storage_test_failed()}</strong>
    · <time datetime={new Date(probe.checked_at * 1000).toISOString()}>{probeTime(probe)}</time>
    {#if probe.failure}
      · {reasonOf(probe.failure)}{/if}
  {:else if check.report}
    {m.storage_test_never()}
  {:else}
    {check.reading ? m.storage_pre_running() : m.storage_state_unknown()}
  {/if}
</span>
{#if check.failed}<span role="alert">{m.storage_request_failed()}</span>{/if}

<style>
  strong {
    color: var(--text-2);
    font-weight: 600;
  }
  [role='alert'] {
    display: block;
    color: var(--danger-text);
  }
</style>
