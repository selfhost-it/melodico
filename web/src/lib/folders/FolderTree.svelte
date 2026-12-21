<script lang="ts">
  import { m } from '../paraglide/messages';
  import type { folderRoute } from '../settings/tabs';
  import type { Root } from './folders';
  import TreeNode from './TreeNode.svelte';

  let { roots, current }: { roots: Root[]; current: ReturnType<typeof folderRoute> } = $props();

  /** Up and down visit visible names only. Left and right operate on a single branch. */
  function move(event: KeyboardEvent) {
    const target = event.target;
    if (!(target instanceof HTMLElement)) return;
    const item = target.closest<HTMLElement>('[role=treeitem]');
    const link = item?.querySelector<HTMLAnchorElement>('a');
    if (!item || !link) return;
    const links = Array.from((event.currentTarget as HTMLElement).querySelectorAll('a'));
    const i = links.indexOf(link);
    const expanded = item.getAttribute('aria-expanded');
    switch (event.key) {
      case 'Home':
        links[0]?.focus();
        break;
      case 'End':
        links.at(-1)?.focus();
        break;
      case 'ArrowDown':
        links[i + 1]?.focus();
        break;
      case 'ArrowUp':
        links[i - 1]?.focus();
        break;
      case 'ArrowLeft':
        if (expanded === 'true') item.querySelector('button')?.click();
        else item.closest('[role=group]')?.previousElementSibling?.querySelector('a')?.focus();
        break;
      case 'ArrowRight':
        if (expanded === 'false') item.querySelector('button')?.click();
        else item.nextElementSibling?.querySelector('a')?.focus();
        break;
      default:
        return;
    }
    event.preventDefault();
  }
</script>

<ul role="tree" aria-label={m.folders_tree()} data-sveltekit-reset="false" onkeydown={move}>
  <TreeNode {roots} {current} root={null} names={[]} />
</ul>

<style>
  ul {
    flex: 0 0 290px;
    min-width: 0;
    margin: 0;
    padding: 14px 10px;
    border-right: 1px solid var(--white-08);
    border-radius: var(--radius-3xl) 0 0 var(--radius-3xl);
    background: var(--surface-sidebar);
    list-style: none;
    overflow: auto;
  }
  @media (max-width: 899px) {
    ul {
      display: none;
    }
  }
</style>
