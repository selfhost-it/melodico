import { tick } from 'svelte';
import { toast } from '../components/toast.svelte';
import { m } from '../paraglide/messages';
import { addTracks, change, moveTrack, removeAt } from './edit';
import { keyMove, moved, rowMenu } from './page';
import type { Playlist } from './queries';

const rowOf = (target: EventTarget | null) =>
  target instanceof Element ? target.closest<HTMLElement>('[data-index]') : null;

const controls = (row: Element) => [...row.querySelectorAll<HTMLElement>('a, button')];

/** Manual edits use positions. Two occurrences of the same track can move independently. */
export class PlaylistRows {
  editable = $derived.by(() => {
    const { mine, kind } = this.playlist();
    return mine && kind === 'manual' && this.canContribute();
  });
  // Show edits immediately. The next reload confirms the server's order.
  entries = $derived.by(() => this.playlist().tracks);
  announcement = $state('');

  constructor(
    private readonly playlist: () => Playlist,
    private readonly canContribute: () => boolean
  ) {}

  title(index: number) {
    const entry = this.entries[index];
    return entry.track?.title ?? entry.unavailable?.title ?? m.playlist_unavailable();
  }

  menu(index: number) {
    return rowMenu(
      index,
      this.entries.length,
      (from, to) => this.#move(from, to),
      (at) => this.#remove(at)
    );
  }

  async #move(from: number, to: number) {
    if (!this.editable || from === to) return;
    const { id } = this.playlist();
    const title = this.title(from);
    this.entries = moved(this.entries, from, to);
    this.announcement = m.playlist_moved({ title, position: to + 1 });
    if (!(await change(() => moveTrack(id, from, to)))) this.entries = this.playlist().tracks;
  }

  async #remove(index: number) {
    if (!this.editable) return;
    const { id } = this.playlist();
    const entry = this.entries[index];
    const title = this.title(index);
    this.entries = this.entries.filter((_, i) => i !== index);
    if (!(await change(() => removeAt(id, index)))) {
      this.entries = this.playlist().tracks;
      return;
    }
    // Only tracks still in the library can be put back.
    const undo = () => void change(() => addTracks(id, [entry.track_id], index));
    toast(
      m.playlist_removed({ title }),
      6000,
      entry.track ? { label: m.undo(), run: undo } : undefined
    );
  }

  attach = (table: HTMLElement) => {
    if (!this.editable) return;
    const controller = new AbortController();
    const { signal } = controller;
    let dragged: number | undefined;

    // Capture before the menu button handles ArrowDown. Focus the same control after moving.
    const keydown = async (event: KeyboardEvent) => {
      const row = rowOf(event.target);
      if (!row || !(event.target instanceof HTMLElement)) return;
      const from = Number(row.dataset.index);
      const to = keyMove(event, from, this.entries.length);
      if (to === undefined) return;
      event.preventDefault();
      event.stopPropagation();
      const part = controls(row).indexOf(event.target);
      void this.#move(from, to);
      await tick();
      const destination = table.querySelector(`[data-index="${to}"]`);
      if (destination) controls(destination)[part]?.focus();
    };
    table.addEventListener('keydown', keydown, { signal, capture: true });
    table.addEventListener(
      'dragstart',
      (event) => {
        const row = rowOf(event.target);
        if (!row || !event.dataTransfer) return;
        dragged = Number(row.dataset.index);
        event.dataTransfer.setData('text/plain', String(dragged));
        event.dataTransfer.effectAllowed = 'move';
      },
      { signal }
    );
    const permit = (event: DragEvent) => {
      if (dragged !== undefined) event.preventDefault();
    };
    // WebKit can drop on dragenter before the first dragover.
    table.addEventListener('dragenter', permit, { signal });
    table.addEventListener('dragover', permit, { signal });
    table.addEventListener(
      'drop',
      (event) => {
        const row = rowOf(event.target);
        if (dragged === undefined || !row) return;
        event.preventDefault();
        void this.#move(dragged, Number(row.dataset.index));
        dragged = undefined;
      },
      { signal }
    );
    table.addEventListener('dragend', () => (dragged = undefined), { signal });
    return () => controller.abort();
  };
}
