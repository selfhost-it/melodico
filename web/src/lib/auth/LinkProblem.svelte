<script lang="ts">
  import { resolve } from '$app/paths';
  import { m } from '../paraglide/messages';
  import Alert from './Alert.svelte';
  import { failureMessage } from './failures';

  /** A link to a new password that cannot be used: why, and the way to sign in. */
  let { error }: { error: unknown } = $props();
</script>

<Alert message={failureMessage(error)} />
<a class="btn btn-secondary btn-lg" href={resolve('/(auth)/login')}>{m.link_to_login()}</a>
