<script lang="ts">
  import { resolve } from '$app/paths';
  import Icon from '../components/Icon.svelte';
  import { m } from '../paraglide/messages';
  import { routePath } from './folders';
  import { folderQuery } from './query';
  import TreeNode from './TreeNode.svelte';

  /**
   * A folder of the tree and, open, its subfolders. The folders down to the
   * page open by themselves; the button opens or closes a folder.
   */
  let { names, current }: { names: string[]; current: string[] } = $props();

  const path = $derived(names.join('/'));
  const here = $derived(path === current.join('/'));
  const onPath = $derived(
    names.length <= current.length && names.every((n, i) => current[i] === n)
  );
  const label = $derived(names.at(-1) ?? m.folders_root());
  // A folder on the way to the page keeps a toggle only until the page changes.
  let toggled: { at: string; open: boolean } | undefined = $state();
  const open = $derived(
    toggled && (!onPath || toggled.at === current.join('/')) ? toggled.open : onPath
  );
  const listing = folderQuery(
    () => path,
    () => open
  );
  const subfolders = $derived(listing.data?.entries.filter((e) => e.kind === 'folder') ?? []);
  const leaf = $derived(listing.isSuccess && subfolders.length === 0);

  let toggle: HTMLButtonElement | undefined = $state();
  let link: HTMLAnchorElement | undefined = $state();
  // A leaf is known only once its listing loads: before its toggle hides, the focus moves to the name.
  $effect.pre(() => {
    if (leaf && toggle && document.activeElement === toggle) link?.focus();
  });
</script>

<li>
  <div class={['row', here && 'here']}>
    <button
      bind:this={toggle}
      type="button"
      class={['toggle', open && 'open', leaf && 'leaf']}
      aria-expanded={leaf ? undefined : open}
      aria-label={open
        ? m.folders_tree_close({ name: label })
        : m.folders_tree_open({ name: label })}
      tabindex={leaf ? -1 : undefined}
      onclick={() => (toggled = { at: current.join('/'), open: !open })}
    >
      <Icon name="chevron-right" size={14} />
    </button>
    <a
      bind:this={link}
      href={resolve('/(app)/folders/[...path]', { path: routePath(names) })}
      aria-current={here ? 'page' : undefined}
    >
      <span class="icon"><Icon name="folder" size={16} /></span>
      <span class="name">{label}</span>
    </a>
  </div>
  {#if open && subfolders.length}
    <ul>
      {#each subfolders as folder (folder.name)}
        <TreeNode names={[...names, folder.name]} {current} />
      {/each}
    </ul>
  {/if}
</li>

<style>
  ul {
    margin: 0;
    padding: 0 0 0 14px;
    list-style: none;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 2px;
    border-radius: var(--radius-lg);
  }

  .row.here {
    background: var(--white-08);
  }

  .toggle {
    display: grid;
    flex: 0 0 24px;
    place-items: center;
    height: 32px;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--text-subtle);
    cursor: pointer;
  }

  .toggle :global(svg) {
    transition: transform 0.15s;
  }

  .toggle.open :global(svg) {
    transform: rotate(90deg);
  }

  .toggle.leaf {
    visibility: hidden;
  }

  a {
    display: flex;
    flex: 1;
    align-items: center;
    gap: var(--space-2);
    min-width: 0;
    height: 32px;
    padding: 0 var(--space-2) 0 2px;
    color: var(--text-3);
    font-size: var(--font-size-md);
    font-weight: 500;
    text-decoration: none;
  }

  a:hover {
    color: var(--text);
  }

  .icon {
    display: grid;
    flex: none;
    color: #f2c14e;
  }

  .here a {
    color: var(--text-strong);
    font-weight: 600;
  }

  .here .icon {
    color: var(--accent);
  }

  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
