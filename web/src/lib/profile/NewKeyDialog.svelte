<script lang="ts">
  import Button from '../components/Button.svelte';
  import Dialog from '../components/Dialog.svelte';
  import { toast } from '../components/toast.svelte';
  import { m } from '../paraglide/messages';
  import Connect from './Connect.svelte';

  /**
   * A key just created, the only time it shows (docs/auth.md): its copy button and how to connect the
   * app. Closing the dialog forgets the key (`onclose`).
   */
  let {
    name,
    secret,
    address,
    username,
    onclose
  }: { name: string; secret: string; address: string; username: string; onclose: () => void } =
    $props();

  let copied = $state(false);
  let field = $state<HTMLInputElement>();

  async function copy() {
    try {
      await navigator.clipboard.writeText(secret);
      copied = true;
    } catch {
      // Without a secure context the browser has no clipboard API: the key is selected instead.
      field?.select();
      toast(m.key_copy_failed());
    }
  }
</script>

<Dialog
  bind:open={() => true, (open) => !open && onclose()}
  title={m.key_dialog_title({ name })}
  description={m.key_dialog_description()}
  closeLabel={m.close()}
>
  <div class="key">
    <label for="new-key" class="visually-hidden">{m.key_label()}</label>
    <input
      id="new-key"
      class="mono"
      readonly
      value={secret}
      bind:this={field}
      onfocus={(event) => event.currentTarget.select()}
    />
    <Button icon="copy" onclick={copy}>{copied ? m.key_copied() : m.key_copy()}</Button>
  </div>
  <Connect {address} {username} />
  <div class="actions">
    <Button variant="primary" onclick={onclose}>{m.key_done()}</Button>
  </div>
</Dialog>

<style>
  .key {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 6px 6px 16px;
    border: 1px solid var(--accent);
    border-radius: var(--radius-2xl);
    background: var(--surface-field);
  }

  input {
    flex: 1;
    min-width: 0;
    border: 0;
    background: transparent;
    color: var(--text-2);
    font-size: var(--font-size-lg);
  }

  .actions {
    display: flex;
    justify-content: flex-end;
  }
</style>
