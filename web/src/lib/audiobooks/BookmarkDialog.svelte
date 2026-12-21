<script lang="ts">
  import Icon from '../components/Icon.svelte';
  import { untrack } from 'svelte';
  import Button from '../components/Button.svelte';
  import Dialog from '../components/Dialog.svelte';
  import TextField from '../components/TextField.svelte';
  import { m } from '../paraglide/messages';
  import { editBookmark } from './api';
  import { bookmarkTime } from './format';
  import type { AudiobookBookmark, AudiobookDetail } from './types';

  let { detail, mark }: { detail: AudiobookDetail; mark: AudiobookBookmark } = $props();
  let open = $state(false);
  let note = $state('');
  let saving = $state(false);
  const title = $derived(m.book_edit());
  $effect(() => {
    if (open)
      untrack(() => {
        note = mark.note ?? '';
      });
  });
  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (saving) return;
    saving = true;
    const saved = await editBookmark(detail, mark.id, note);
    saving = false;
    if (saved) open = false;
  }
</script>

<Dialog
  bind:open
  {title}
  description={m.book_mark_at(bookmarkTime(detail, mark))}
  closeLabel={m.close()}
>
  {#snippet trigger(props)}
    <button {...props} type="button" class="btn btn-icon" aria-label={title}>
      <Icon name="edit" size={18} />
    </button>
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
