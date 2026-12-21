<script lang="ts">
  import { resolve } from '$app/paths';
  import { m } from '../../paraglide/messages';
  import type { Availability } from './panel';
  let { available, admin }: { available: Availability; admin: boolean } = $props();
</script>

{#if available === 'permission'}{m.cover_ai_no_permission()}
{:else}
  {m.cover_ai_no_provider()}
  {#if admin}<a href={resolve('/(app)/settings/[...section]', { section: 'services' })}>
      {m.cover_ai_no_provider_where()}
    </a>
  {:else}{m.cover_ai_no_provider_where()}{/if}
{/if}
