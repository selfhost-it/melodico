<script lang="ts">
  import Button from '../components/Button.svelte';
  import Icon from '../components/Icon.svelte';
  import { toast } from '../components/toast.svelte';
  import { m } from '../paraglide/messages';

  /** A link to send (a new password) with its copy button, as on the Users page. */
  let { link, label }: { link: string; label: string } = $props();

  let copied = $state(false);
  let field = $state<HTMLInputElement>();
  const id = $props.id();

  async function copy() {
    try {
      await navigator.clipboard.writeText(link);
      copied = true;
    } catch {
      // Without a secure context the browser has no clipboard API: the link is selected instead.
      field?.select();
      toast(m.users_copy_failed());
    }
  }
</script>

<div class="link">
  <Icon name="key" size={18} />
  <label for={id} class="visually-hidden">{label}</label>
  <input
    {id}
    class="mono"
    readonly
    value={link}
    bind:this={field}
    onfocus={(event) => event.currentTarget.select()}
  />
  <Button icon="copy" onclick={copy}>{copied ? m.users_copied() : m.users_copy()}</Button>
</div>

<style>
  .link {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 6px 6px 14px;
    border: 1px solid var(--accent);
    border-radius: var(--radius-2xl);
    background: var(--surface-field);
    color: var(--text-muted);
  }

  input {
    flex: 1;
    min-width: 0;
    border: 0;
    background: transparent;
    color: var(--text-2);
    font-size: var(--font-size-md);
  }
</style>
