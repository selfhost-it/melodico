import { SvelteMap } from 'svelte/reactivity';
import { aiErrorMessage } from '../../ai/ai';
import { api, ApiError, keys, queryClient } from '../../api';
import { toast } from '../../components/toast.svelte';
import { m } from '../../paraglide/messages';
import { getLocale } from '../../paraglide/runtime';
import {
  chooseCover,
  coverFileOk,
  coverPrompt,
  deleteCover,
  generateCover,
  uploadCover,
  type CoverImage,
  type Panel
} from '../cover';
import { coverPanelKey } from '../queries';
import {
  generationError,
  genOff,
  preview,
  select,
  type GenerationError,
  type Selection
} from './panel';

// A paid request can outlive the dialog and its page. Only its kind survives navigation.
const pending = new SvelteMap<string, 'suggest' | 'generate'>();
export class CoverOperations {
  selection = $state<Selection>();
  phase = $state<'idle' | 'upload' | 'delete' | 'apply'>('idle');
  suggested = $state(false);
  description = $state('');
  error = $state<GenerationError>();
  #key: string;
  #request = $derived.by(() => pending.get(this.#key));
  suggesting = $derived(this.#request === 'suggest');
  generating = $derived(this.#request === 'generate');
  canUpload = $derived(this.phase === 'idle' && !this.suggesting);
  busy = $derived(!this.canUpload || this.generating);
  shown = $derived.by(() => {
    const panel = this.panel();
    return panel && this.selection ? preview(panel, this.selection, this.busy) : undefined;
  });
  #session = 0;

  constructor(
    userId: number,
    private readonly id: number,
    private readonly panel: () => Panel | undefined,
    private readonly applied: () => void
  ) {
    this.#key = `${userId}:${id}`;
  }

  #refresh() {
    return queryClient.invalidateQueries({ queryKey: coverPanelKey(this.id) });
  }

  reset() {
    this.#session++;
    this.selection = undefined;
    this.phase = 'idle';
    this.description = '';
    this.suggested = false;
    this.clear();
  }

  reuse = (text: string) => {
    this.description = text;
    this.clear();
  };

  clear = () => {
    this.error = undefined;
  };

  suggest = async () => {
    if (this.busy) return;
    const token = this.#session;
    pending.set(this.#key, 'suggest');
    try {
      const result = await coverPrompt(api, this.id, getLocale());
      if (token !== this.#session) return;
      this.reuse(result.prompt);
      this.suggested = true;
    } catch (e) {
      if (token !== this.#session || (e instanceof ApiError && e.status === 403)) return;
      if (e instanceof ApiError && e.status === 504) toast(m.cover_ai_prompt_timeout());
      else toast(aiErrorMessage(e) ?? m.cover_ai_prompt_failed());
    } finally {
      pending.delete(this.#key);
    }
  };

  generate = async () => {
    const panel = this.panel();
    if (!panel || genOff(this.description, this.busy, panel.usage)) return;
    const token = this.#session;
    const selected = this.selection?.sel;
    pending.set(this.#key, 'generate');
    this.clear();
    try {
      const saved = await generateCover(api, this.id, this.description);
      // Finishing in the background is intentional. Refresh history even after closing the dialog.
      await this.#refresh();
      if (
        token === this.#session &&
        this.selection?.src === 'ai' &&
        this.selection.sel === selected
      )
        this.selection = { src: 'ai', sel: saved.id };
    } catch (e) {
      if (token === this.#session && !(e instanceof ApiError && e.status === 403))
        this.error = generationError(e);
    } finally {
      pending.delete(this.#key);
    }
  };

  #failure(e: unknown, upload = false) {
    if (e instanceof ApiError && e.status === 403) return;
    const invalid = upload && e instanceof ApiError && [413, 422].includes(e.status);
    toast(invalid ? m.playlist_cover_invalid() : m.playlist_cover_failed());
  }

  upload = async (file?: File) => {
    if (!file || !this.canUpload) return;
    if (!coverFileOk(file)) {
      toast(m.playlist_cover_invalid());
      return;
    }
    const token = this.#session;
    const selected = this.selection?.sel;
    this.phase = 'upload';
    try {
      const image = await uploadCover(api, this.id, file);
      await this.#refresh();
      if (
        token === this.#session &&
        this.selection?.src === 'upload' &&
        this.selection.sel === selected
      )
        this.selection = { src: 'upload', sel: image.id };
    } catch (e) {
      if (token === this.#session) this.#failure(e, true);
    } finally {
      if (token === this.#session) this.phase = 'idle';
    }
  };

  remove = async (image: CoverImage) => {
    if (this.busy || image.id === this.panel()?.cover_id) return;
    const token = this.#session;
    this.phase = 'delete';
    try {
      await deleteCover(api, this.id, image.id);
      await this.#refresh();
      if (token !== this.#session) return;
      const panel = this.panel();
      if (this.selection?.sel === image.id && panel)
        this.selection = select(
          this.selection.src,
          panel.images.filter((i) => i.id !== image.id)
        );
      toast(m.cover_deleted());
    } catch (e) {
      if (token === this.#session) this.#failure(e);
      await this.#refresh();
    } finally {
      if (token === this.#session) this.phase = 'idle';
    }
  };

  apply = async () => {
    const shown = this.shown;
    if (!shown?.canApply) return;
    const token = this.#session;
    this.phase = 'apply';
    try {
      await chooseCover(
        api,
        this.id,
        shown.image ? { mode: 'image', image_id: shown.image.id } : { mode: 'collage' }
      );
      if (token === this.#session) this.applied();
      toast(m.cover_applied());
    } catch (e) {
      if (token === this.#session) this.#failure(e);
    } finally {
      await queryClient.invalidateQueries({ queryKey: keys.playlists });
      if (token === this.#session) this.phase = 'idle';
    }
  };
}
