<script lang="ts">
  import { page } from '$app/state';
  import { settingsHref } from '../tabs';
  import Destinations from './Destinations.svelte';
  import ExportProgress from './ExportProgress.svelte';
  import SaveDialog from './SaveDialog.svelte';
  import { changedCategories } from './destinations';
  import type { StorageDraft } from './draft.svelte';
  import Icon from '../../components/Icon.svelte';
  import { m } from '../../paraglide/messages';
  import Section from '../../profile/Section.svelte';
  import type { ServerAdminInfo, Settings } from '../settings';
  import type { AccessChecks } from './access.svelte';
  import AccessRows from './AccessRows.svelte';
  import AccessPill from './AccessPill.svelte';
  import { nameOf } from './status';

  let {
    access,
    draft,
    storage,
    server
  }: {
    access: AccessChecks;
    draft: StorageDraft;
    storage: Settings['storage'];
    server: ServerAdminInfo;
  } = $props();
  const roots = $derived(access.configured(server));
  const changes = $derived(changedCategories(storage, draft.changes, roots));
  const moving = $derived(changes.filter((item) => item.destination === 'album'));
  const busy = $derived(draft.saving || moving.some((item) => access[item.library].testing));
  const source = $derived(m.storage_sources({ link: '@' }).split('@'));
  let failed = $state(false);
  let open = $state(false);
  let trigger = $state<HTMLButtonElement>();

  async function save(exportExisting = false) {
    if (busy || !changes.length) return;
    failed = false;
    if (moving.length && !open) {
      open = true;
      return;
    }
    if (await draft.save(changes, exportExisting)) {
      open = false;
      access.read();
    } else failed = true;
  }

  let panel = $state<HTMLDivElement>();
  $effect(() => {
    const target = panel;
    if (!target || page.url.hash !== '#storage') return;
    const frame = requestAnimationFrame(() => {
      target.focus();
      target.scrollIntoView();
    });
    return () => cancelAnimationFrame(frame);
  });
</script>

{#if roots.length}
  <div id="storage" tabindex="-1" bind:this={panel}>
    <Section title={m.storage_title()} icon="database">
      <div class="columns intro">
        <p>
          {m.storage_intro()}
          {source[0]}<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- settingsHref resolves the section -->
          <a href={settingsHref('services')}>{m.settings_services()}</a>{source[1]}
        </p>
        <p>{m.storage_recheck_hint()}</p>
      </div>
      {#each roots as library (library)}
        {@const check = access[library]}
        {@const active = Object.values(storage[library]).includes('album')}
        {@const usesFolder = active || moving.some((item) => item.library === library)}
        <section aria-labelledby={'storage-' + library}>
          <header>
            <Icon name={library === 'music' ? 'track' : 'audiobook'} />
            <h3 id={'storage-' + library}>{nameOf(library)}</h3>
            <bdi>{server[`${library}_dir`]?.path}</bdi>
            <AccessPill {check} {active} />
          </header>
          <div class="columns">
            <Destinations {check} {storage} {draft} legacy={!!server.lyrics_dir} />
            <AccessRows {access} {server} {library} {usesFolder} {active} />
          </div>
        </section>
      {/each}
      <div class="save">
        <button
          type="button"
          bind:this={trigger}
          class="btn btn-primary"
          aria-disabled={busy || !changes.length}
          onclick={() => save()}
        >
          {m.settings_save()}
        </button>
        <span role="status">
          {#if changes.length}{m.storage_unsaved({ count: changes.length })}{/if}
        </span>
        <ExportProgress {access} />
      </div>
      <SaveDialog
        bind:open
        {access}
        changes={moving}
        {busy}
        {failed}
        onsave={save}
        returnFocus={() => trigger}
      />
    </Section>
  </div>
{/if}

<style>
  #storage {
    grid-column: 1/-1;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .columns {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(400px, 100%), 1fr));
    gap: 0 40px;
  }
  .intro {
    row-gap: 10px;
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }
  a {
    text-decoration: underline;
    text-underline-offset: 3px;
    font-weight: 600;
    color: var(--text);
  }
  .save {
    display: flex;
    flex-wrap: wrap;
    gap: 12px;
    align-items: center;
    border-top: 1px solid var(--white-12);
    padding-top: 16px;
  }
  .save span {
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }
  h3,
  p {
    margin: 0;
  }
  section {
    border-top: 1px solid var(--white-12);
    padding-top: 16px;
  }
  header {
    display: grid;
    grid-template-columns: auto auto minmax(0, 1fr) auto;
    align-items: center;
    gap: 6px 12px;
    margin-bottom: 12px;
  }
  header :global(svg) {
    color: var(--text-2);
  }
  h3 {
    font-size: 1rem;
    font-weight: 700;
  }
  bdi {
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }
  @media (max-width: 640px) {
    header {
      grid-template-columns: auto minmax(0, 1fr) auto;
    }
    bdi {
      grid-column: 2/-1;
      grid-row: 2;
    }
  }
</style>
