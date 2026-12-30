<script lang="ts">
  import Button from '../../components/Button.svelte';
  import { m } from '../../paraglide/messages';
  import type { RootCheck } from './access.svelte';
  import { nameOf } from './status';

  let { check, primary = false }: { check: RootCheck; primary?: boolean } = $props();
  const text = $derived(check.testing ? m.storage_recheck_running() : m.storage_recheck());
</script>

<Button
  variant={primary ? 'primary' : 'secondary'}
  icon="refresh"
  label={text + ' · ' + nameOf(check.library)}
  aria-disabled={check.testing}
  onclick={() => check.check('recheck')}
>
  {text}
</Button>
