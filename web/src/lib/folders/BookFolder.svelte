<script lang="ts">
  import { resolve } from '$app/paths';
  import { createQuery } from '@tanstack/svelte-query';
  import { request } from '../audiobooks/api';
  import { clock } from '../audiobooks/format';
  import Icon from '../components/Icon.svelte';
  import { m } from '../paraglide/messages';
  import PageState from '../shell/PageState.svelte';
  import { namesOf, routePath } from './folders';

  type Folder = {
    folders: string[];
    files: { name: string; book_id: number; title: string; duration_ms: number }[];
  };
  let { path }: { path: string } = $props();
  const names = $derived(namesOf(path));
  const folder = createQuery(() => ({
    queryKey: ['folders', 'audiobooks', path],
    queryFn: () => request<Folder>('folders/audiobooks?path=' + encodeURIComponent(path))
  }));
  const href = (parts: string[]) =>
    resolve('/(app)/folders/[...path]?library=audiobooks', { path: routePath(parts) });
</script>

<div class="panel">
  <nav aria-label={m.folders_breadcrumb()}>
    {#each [m.nav_audiobooks(), ...names] as name, i (i)}
      {#if i}<Icon name="chevron-right" size={14} />{/if}
      <a href={href(names.slice(0, i))} aria-current={i === names.length ? 'page' : undefined}>
        {name}
      </a>
    {/each}
  </nav>
  <h2>{names.at(-1) ?? m.nav_audiobooks()}</h2>
  <PageState
    loading={folder.isPending}
    error={folder.isError}
    empty={folder.data?.folders.length === 0 && folder.data.files.length === 0}
    emptyIcon="folder"
    emptyTitle={m.folders_empty()}
    onretry={() => folder.refetch()}
  >
    <ul>
      {#each folder.data?.folders ?? [] as name (name)}
        <li><a href={href([...names, name])}><Icon name="folder" />{name}</a></li>
      {/each}
      {#each folder.data?.files ?? [] as file (file.name)}
        <li>
          <a href={resolve('/(app)/audiobooks/[id]', { id: String(file.book_id) })}>
            <Icon name="audiobook" /><span>{file.name}<small>{file.title}</small></span><span
              class="mono"
            >
              {clock(file.duration_ms)}
            </span>
          </a>
        </li>
      {/each}
    </ul>
  </PageState>
</div>

<style>
  .panel {
    padding: clamp(12px, 3vw, 32px);
    border-radius: 20px;
    background: var(--surface-raised);
    border: 1px solid var(--white-08);
    overflow-wrap: anywhere;
  }
  nav,
  a {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  nav {
    flex-wrap: wrap;
  }
  a {
    min-height: 44px;
  }
  nav a,
  small,
  .mono {
    color: var(--text-muted);
  }
  a[aria-current] {
    color: var(--text);
  }
  a:hover {
    text-decoration: underline;
  }
  h2 {
    font-size: 32px;
  }
  ul {
    list-style: none;
    padding: 0;
  }
  li a {
    padding: 8px;
    gap: 16px;
    border-top: 1px solid var(--white-08);
  }
  li a:hover {
    background: var(--white-06);
  }
  small {
    display: block;
  }
  .mono {
    margin-left: auto;
  }
</style>
