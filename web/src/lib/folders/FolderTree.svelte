<script lang="ts">
  import { m } from '../paraglide/messages';
  import TreeNode from './TreeNode.svelte';

  /** The tree of the folders beside the folder open. */
  let { current }: { current: string[] } = $props();
</script>

<nav aria-label={m.folders_tree()}>
  <ul>
    <TreeNode names={[]} {current} />
  </ul>
</nav>

<style>
  nav {
    flex: 0 0 290px;
    align-self: stretch;
    min-width: 0;
    padding: 14px 10px;
    border-right: 1px solid var(--white-08);
    border-radius: var(--radius-panel) 0 0 var(--radius-panel);
    background: var(--surface-sidebar);
  }

  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  /* On a phone the breadcrumb is the way up and down. */
  @media (max-width: 900px) {
    nav {
      display: none;
    }
  }
</style>
