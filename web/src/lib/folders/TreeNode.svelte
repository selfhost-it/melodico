<script lang="ts">
  import type { folderRoute } from '../settings/tabs';
  import Icon from '../components/Icon.svelte';
  import { m } from '../paraglide/messages';
  import { folderHref, type Root } from './folders';
  import { folderQuery } from './query';
  import TreeNode from './TreeNode.svelte';

  /**
   * A folder of the tree and, open, its subfolders. The folders down to the
   * page open by themselves; the button opens or closes a folder.
   */
  let {
    roots,
    root,
    names,
    current
  }: {
    roots: Root[];
    root: Root | null;
    names: string[];
    current: ReturnType<typeof folderRoute>;
  } = $props();

  const path = $derived(names.join('/'));
  const library = $derived(root?.id ?? null);
  const here = $derived(current.root === library && path === current.names.join('/'));
  const onPath = $derived(
    !root ||
      (current.root === library &&
        names.length <= current.names.length &&
        names.every((n, i) => current.names[i] === n))
  );
  const label = $derived(names.at(-1) ?? root?.name ?? m.nav_folders());
  let toggled: { at: typeof current; open: boolean } | undefined = $state.raw();
  const open = $derived(toggled && (!onPath || toggled.at === current) ? toggled.open : onPath);
  const listing = folderQuery(
    () => library,
    () => path,
    () => open
  );
  const subfolders = $derived(
    (listing.data?.books ?? listing.data?.music)?.entries.filter((e) => e.kind === 'folder') ?? []
  );
  const leaf = $derived(root ? listing.isSuccess && subfolders.length === 0 : !roots.length);

  const group = $props.id();
  let toggle: HTMLButtonElement | undefined = $state.raw();
  let link: HTMLAnchorElement | undefined = $state.raw();
  // A leaf is known only once its listing loads: before its toggle hides, the focus moves to the name.
  $effect.pre(() => {
    if (leaf && toggle && document.activeElement === toggle) link?.focus();
  });
</script>

<li role="none">
  <div
    class={['row', here && 'here']}
    role="treeitem"
    aria-label={label}
    aria-selected={here}
    aria-expanded={leaf ? undefined : open}
    aria-owns={open && !leaf ? group : undefined}
  >
    <button
      bind:this={toggle}
      type="button"
      class={['toggle', open && 'open', leaf && 'leaf']}
      aria-expanded={leaf ? undefined : open}
      aria-label={open
        ? m.folders_tree_close({ name: label })
        : m.folders_tree_open({ name: label })}
      tabindex={leaf ? -1 : undefined}
      onclick={() => (toggled = { at: current, open: !open })}
    >
      <Icon name="chevron-right" size={14} />
    </button>
    <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- folderHref resolves the section -->
    <a bind:this={link} href={folderHref(library, names)} aria-current={here ? 'page' : undefined}>
      <span class="icon"><Icon name="folder" size={16} /></span>
      <span class="name">{label}</span>
    </a>
  </div>
  {#if open && !leaf}
    <ul role="group" id={group}>
      {#if !root}
        {#each roots as child (child.id)}
          <TreeNode {roots} root={child} names={[]} {current} />
        {/each}
      {:else}
        {#each subfolders as folder (folder.name)}
          <TreeNode {roots} {root} names={[...names, folder.name]} {current} />
        {/each}
      {/if}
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
