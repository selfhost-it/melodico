<script lang="ts">
  import { openAuthorMetadata } from '../openlibrary/panel';
  import type { MenuItem } from '../components/menu';
  import DropdownMenu from '../components/DropdownMenu.svelte';
  import { m } from '../paraglide/messages';
  import type { Author } from './authors';
  import EditAuthor from './EditAuthor.svelte';

  let { author, compact, metadata }: { author: Author; compact: boolean; metadata: boolean } =
    $props();
  let trigger: HTMLSpanElement;
  let editing = $state(false);

  const items = $derived.by(() => {
    const actions: MenuItem[] = [
      { icon: 'edit', label: m.author_edit_menu(), onSelect: () => (editing = true) }
    ];
    if (metadata)
      actions.unshift({
        icon: 'search',
        label: m.book_metadata(),
        onSelect: () =>
          openAuthorMetadata(
            author.id,
            author.tag_name,
            trigger.querySelector('button') ?? undefined
          )
      });
    return actions;
  });

  function close() {
    editing = false;
    requestAnimationFrame(() => trigger?.querySelector('button')?.focus({ preventScroll: true }));
  }
</script>

<span bind:this={trigger} data-detail-action="menu">
  <DropdownMenu
    label={m.action_more({ title: author.name })}
    menuLabel={m.action_more({ title: author.name })}
    size={compact ? 'md' : 'lg'}
    width={252}
    {items}
  />
</span>
{#if editing}
  <EditAuthor {author} onclose={close} />
{/if}

<style>
  span {
    display: flex;
    flex: none;
  }
</style>
