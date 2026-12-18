<script lang="ts">
  import Icon from '../components/Icon.svelte';
  import { untrack } from 'svelte';
  import Button from '../components/Button.svelte';
  import Dialog from '../components/Dialog.svelte';
  import TextField from '../components/TextField.svelte';
  import { m } from '../paraglide/messages';
  import { addBookmark, editBookmark } from './api';
  import { clock } from './format';
  import type { AudiobookBookmark } from './types';

  let { id, position, mark }: { id: number; position: number; mark?: AudiobookBookmark } = $props();
  let open = $state(false);
  let note = $state('');
  let at = $state(0);
  let saving = $state(false);
  const title = $derived(mark ? m.book_edit() : m.book_add());
  $effect(() => {
    if (open)
      untrack(() => {
        note = mark?.note ?? '';
        at = position;
      });
  });
  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (saving) return;
    saving = true;
    const saved = mark ? await editBookmark(id, mark.id, note) : await addBookmark(id, at, note);
    saving = false;
    if (saved) open = false;
  }
</script>

<Dialog bind:open {title} description={clock(at)} closeLabel={m.close()}>
  {#snippet trigger(props)}
    {#if mark}
      <button {...props} type="button" class="btn btn-icon" aria-label={title}>
        <Icon name="edit" size={18} />
      </button>
    {:else}
      <button {...props} type="button" class="btn btn-secondary btn-lg">
        <Icon name="bookmark" size={18} />{title}
      </button>
    {/if}
  {/snippet}
  <form onsubmit={submit}>
    <TextField label={m.book_note()} bind:value={note} placeholder={m.book_blank()} />
    <div>
      <Button onclick={() => (open = false)}>{m.cancel()}</Button><Button
        type="submit"
        variant="primary"
        disabled={saving}
      >
        {m.save()}
      </Button>
    </div>
  </form>
</Dialog>

<style>
  div {
    display: flex;
    justify-content: flex-end;
    gap: 12px;
    margin-top: 24px;
  }
  form :global(input) {
    min-width: 0;
  }
</style>
