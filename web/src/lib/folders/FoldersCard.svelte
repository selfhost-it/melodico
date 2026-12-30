<script lang="ts">
  import { page } from '$app/state';
  import Icon from '../components/Icon.svelte';
  import { m } from '../paraglide/messages';
  import type { ServerAdminInfo } from '../settings/settings';
  import { folderRoute } from '../settings/tabs';
  import { meQuery } from '../shell/session';
  import FolderBrowser from './FolderBrowser.svelte';
  import FolderTree from './FolderTree.svelte';
  import { rootsOf } from './folders';
  import Totals from './Totals.svelte';

  let { server }: { server: ServerAdminInfo } = $props();
  const me = meQuery();
  const roots = $derived(rootsOf(server).filter((root) => me.data?.libraries.includes(root.id)));
  const current = $derived(folderRoute(page.params.section ?? ''));
</script>

<section aria-labelledby="settings-folders">
  <header>
    <div>
      <h2 id="settings-folders"><Icon name="folder" />{m.nav_folders()}</h2>
      <p>{m.folders_intro()}</p>
    </div>
    {#if roots.some((root) => root.id === 'music')}<Totals />{/if}
  </header>
  <div class="browser">
    <FolderTree {roots} {current} />
    <FolderBrowser {roots} {current} />
  </div>
</section>

<style>
  section {
    grid-column: 1/-1;
    min-width: 0;
    padding: var(--space-5);
    border: 1px solid var(--white-07);
    border-radius: var(--radius-panel);
    background: var(--surface-raised);
  }
  header {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: end;
    gap: 16px;
    margin-bottom: 16px;
  }
  h2 {
    display: flex;
    align-items: center;
    gap: 10px;
    margin: 0;
    font-size: var(--font-size-h4);
    line-height: 1.1;
  }
  h2 :global(svg) {
    color: var(--text-2);
  }
  p {
    max-width: 560px;
    margin: 6px 0 0;
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }
  .browser {
    display: flex;
    min-height: 600px;
    background: var(--surface-field);
    border: 1px solid var(--white-07);
    border-radius: var(--radius-3xl);
  }
  @media (max-width: 600px) {
    section {
      padding: 14px;
    }
    .browser {
      margin-inline: -8px;
    }
  }
</style>
