<script lang="ts">
  import { untrack } from 'svelte';
  import AiCostNote from '../ai/AiCostNote.svelte';
  import { aiErrorMessage } from '../ai/ai';
  import { ApiError, api, keys, queryClient } from '../api';
  import Button from '../components/Button.svelte';
  import Dialog from '../components/Dialog.svelte';
  import { toast } from '../components/toast.svelte';
  import { m } from '../paraglide/messages';
  import { coverPrompt, generateCover } from './cover';

  /**
   * "Genera copertina": the prompt of the cover, drafted by the server, which the user may
   * change; the fixed rules, which the server adds to every prompt, show under it.
   */
  let { open = $bindable(false), id }: { open?: boolean; id: number } = $props();

  const promptMax = 2000;
  let prompt = $state('');
  let loading = $state(false);
  let busy = $state(false);
  let error = $state('');

  /** The message of a failed call: an AI error by its code, else a general one. */
  function failure(e: unknown, fallback: string): string {
    return aiErrorMessage(e) ?? fallback;
  }

  // Each opening asks for a new draft.
  $effect(() => {
    if (!open) return;
    untrack(() => void load());
  });

  async function load() {
    prompt = '';
    error = '';
    loading = true;
    try {
      prompt = (await coverPrompt(api, id)).prompt;
    } catch (e) {
      // A 403 has its toast already; the user may still write a prompt.
      if (!(e instanceof ApiError && e.status === 403))
        error = failure(e, m.cover_ai_prompt_failed());
    } finally {
      loading = false;
    }
  }

  async function generate(event: SubmitEvent) {
    event.preventDefault();
    error = '';
    busy = true;
    try {
      await generateCover(api, id, prompt);
      await queryClient.invalidateQueries({ queryKey: keys.playlists });
      open = false;
      toast(m.cover_ai_done());
    } catch (e) {
      if (!(e instanceof ApiError && e.status === 403)) error = failure(e, m.cover_ai_failed());
    } finally {
      busy = false;
    }
  }
</script>

<Dialog bind:open title={m.cover_ai_title()} closeLabel={m.close()}>
  <form class="form" onsubmit={generate} aria-busy={loading || busy}>
    <div class="field">
      <label for="cover-ai-prompt">{m.cover_ai_prompt()}</label>
      <textarea
        id="cover-ai-prompt"
        bind:value={prompt}
        rows="6"
        maxlength={promptMax}
        required
        disabled={busy}
        placeholder={loading ? m.cover_ai_drafting() : undefined}
        aria-describedby="cover-ai-rules cover-ai-costs"></textarea>
      <p id="cover-ai-rules" class="rules">{m.cover_ai_rules()}</p>
    </div>
    <AiCostNote id="cover-ai-costs" />
    {#if error}<p class="error" role="alert">{error}</p>{/if}
    {#if busy}<p class="status" role="status">{m.cover_ai_generating()}</p>{/if}
    <div class="buttons">
      <Button variant="ghost" onclick={() => (open = false)}>{m.cancel()}</Button>
      <Button type="submit" variant="primary" disabled={busy || loading || !prompt.trim()}>
        {m.cover_ai_generate()}
      </Button>
    </div>
  </form>
</Dialog>

<style>
  .form,
  .field {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  .field {
    gap: var(--space-2);
  }

  label {
    color: var(--text-3);
    font-size: var(--font-size-md);
    font-weight: 600;
  }

  textarea {
    box-sizing: border-box;
    padding: 12px 14px;
    border: 1px solid var(--white-18);
    border-radius: var(--radius-xl);
    background: var(--surface-field);
    color: var(--text);
    font: inherit;
    font-size: var(--font-size-md);
    resize: vertical;
  }

  textarea::placeholder {
    color: var(--text-muted);
  }

  p {
    margin: 0;
    font-size: var(--font-size-sm);
  }

  .rules,
  .status {
    color: var(--text-muted);
  }

  .error {
    color: var(--danger);
  }

  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: var(--space-2);
  }
</style>
