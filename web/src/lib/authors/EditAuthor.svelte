<script lang="ts">
  import { untrack } from 'svelte';
  import { ApiError, queryClient } from '../api';
  import Button from '../components/Button.svelte';
  import Dialog from '../components/Dialog.svelte';
  import TextField from '../components/TextField.svelte';
  import { toast } from '../components/toast.svelte';
  import { m } from '../paraglide/messages';
  import { coverFileOk, coverTypes } from '../playlists/cover';
  import { authorsKey, editAuthor, removeAuthorImage, uploadAuthorImage } from './api';
  import { sortName, type Author } from './authors';
  import AuthorPortrait from './AuthorPortrait.svelte';

  let { author, onclose }: { author: Author; onclose: () => void } = $props();
  const id = $props.id();
  // A refresh in another tab must not change this draft or turn an untouched field into an edit.
  let original = $state(untrack(() => ({ name: author.name, sort: author.sort_name ?? '' })));
  let name = $state(untrack(() => original.name));
  let sort = $state(untrack(() => original.sort));
  const auto = $derived(sortName(name.trim() || author.tag_name));
  let form: HTMLFormElement;
  let picker: HTMLInputElement;
  let file = $state<File>();
  let removed = $state(false);
  let preview = $state<string>();
  let busy = $state(false);
  let invalid = $state<'name' | 'sort'>();
  $effect(() => {
    if (!file) return;
    const url = URL.createObjectURL(file);
    preview = url;
    return () => URL.revokeObjectURL(url);
  });

  function select() {
    const next = picker.files?.[0];
    picker.value = '';
    if (!next) return;
    if (!coverFileOk(next)) {
      toast(m.author_edit_photo_invalid());
      return;
    }
    file = next;
    removed = false;
  }

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (busy) return;
    busy = true;
    invalid = undefined;
    const changes = {
      name: name !== original.name ? name : undefined,
      sort_name: sort !== original.sort ? sort : undefined
    };
    let writingPhoto = false;
    try {
      if (changes.name !== undefined || changes.sort_name !== undefined) {
        await editAuthor(author.id, changes);
        original = { name, sort };
      }
      writingPhoto = true;
      if (file) await uploadAuthorImage(author.id, file);
      else if (removed && author.image) await removeAuthorImage(author.id);
      await queryClient.invalidateQueries({ queryKey: authorsKey });
      onclose();
    } catch (error) {
      const status = error instanceof ApiError ? error.status : undefined;
      if (status === 403) return;
      if (!writingPhoto && status === 422) {
        invalid = changes.name === undefined || sort.trim().length > 200 ? 'sort' : 'name';
      } else if (writingPhoto && (status === 413 || status === 422)) {
        toast(m.author_edit_photo_invalid());
      } else toast(m.action_failed());
    } finally {
      busy = false;
    }
  }
</script>

<Dialog
  bind:open={
    () => true,
    (next) => {
      if (!next && !busy) onclose();
    }
  }
  title={m.author_edit_title()}
  closeLabel={m.close()}
  {busy}
  initialFocus={() => form?.querySelector('input') ?? undefined}
>
  <form {id} bind:this={form} onsubmit={save}>
    <TextField
      label={m.author_edit_name()}
      bind:value={name}
      maxlength={200}
      hint={m.author_edit_name_hint({ tag: author.tag_name })}
      disabled={busy}
      error={invalid === 'name' ? m.author_edit_too_long() : undefined}
      oninput={() => (invalid = undefined)}
    />
    <TextField
      label={m.author_edit_sort()}
      bind:value={sort}
      maxlength={200}
      placeholder={auto}
      hint={m.author_edit_sort_hint({ auto })}
      disabled={busy}
      error={invalid === 'sort' ? m.author_edit_too_long() : undefined}
      oninput={() => (invalid = undefined)}
    />
    <div class="photo">
      <div class="preview">
        {#if file && preview}
          <img src={preview} alt="" />
        {:else}
          <AuthorPortrait
            author={{
              ...author,
              name: name.trim() || author.tag_name,
              image: removed ? null : author.image
            }}
            size={128}
          />
        {/if}
      </div>
      <input
        type="file"
        accept={coverTypes.join(',')}
        hidden
        bind:this={picker}
        onchange={select}
        disabled={busy}
      />
      <div class="tools">
        <Button disabled={busy} onclick={() => picker.click()}>
          {m.author_edit_photo_upload()}
        </Button>
        {#if file || (author.image && !removed)}
          <Button
            variant="ghost"
            disabled={busy}
            onclick={() => {
              file = undefined;
              removed = true;
            }}
          >
            {m.author_edit_photo_remove()}
          </Button>
        {/if}
      </div>
    </div>
  </form>
  {#snippet footer()}
    <Button variant="ghost" disabled={busy} onclick={onclose}>{m.cancel()}</Button>
    <Button variant="primary" type="submit" form={id} disabled={busy}>{m.save()}</Button>
  {/snippet}
</Dialog>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: 20px;
    overflow-wrap: anywhere;
  }
  form :global(input) {
    min-width: 0;
  }
  .photo,
  .tools {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 12px;
  }
  .tools {
    flex: 1;
    gap: 4px;
  }
  .preview {
    position: relative;
    flex: none;
    width: 96px;
    height: 96px;
    border-radius: 50%;
    overflow: hidden;
  }
  img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
</style>
