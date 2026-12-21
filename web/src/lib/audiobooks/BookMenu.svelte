<script lang="ts">
  import { searchable } from '../openlibrary/openlibrary';
  import type { Snippet } from 'svelte';
  import { can } from '../actions/actions';
  import ContextMenu from '../components/ContextMenu.svelte';
  import { type Me, serverQuery } from '../shell/session';
  import { stateOf } from './listen.svelte';
  import { bookMenu, type RestoreFocus } from './menu';
  import type { Audiobook } from './types';

  const server = serverQuery();
  let {
    books,
    me,
    restore,
    children
  }: {
    books: Audiobook[];
    me?: Me;
    restore: RestoreFocus;
    children: Snippet;
  } = $props();
  let selected = $state<number>();
  const book = $derived(selected === undefined ? undefined : books.find((b) => b.id === selected));
  const actions = $derived(
    book
      ? bookMenu(
          book,
          stateOf(book),
          { ...can(me), metadata: searchable(me, server.data?.features) },
          restore
        )
      : { items: [] }
  );

  // Both virtual views put data-index on each item. Pick on touch too for a long press.
  function pick(event: MouseEvent) {
    const row = (event.target as Element).closest<HTMLElement>('[data-index]');
    selected = row ? books[Number(row.dataset.index)]?.id : undefined;
    if (!selected && event.type === 'contextmenu') event.stopPropagation();
  }
</script>

<div
  oncontextmenucapture={pick}
  onpointerdowncapture={(event) => {
    if (event.pointerType !== 'mouse') pick(event);
  }}
>
  <ContextMenu {...actions}>{@render children()}</ContextMenu>
</div>
