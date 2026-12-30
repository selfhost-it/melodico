<script lang="ts">
  import { Tabs } from 'bits-ui';
  import { untrack } from 'svelte';
  import { m } from '../../paraglide/messages';
  import Icon from '../../components/Icon.svelte';
  import GuideCode from '../GuideCode.svelte';
  import GuideSheet from '../GuideSheet.svelte';
  import type { ServerAdminInfo } from '../settings';
  import type { LibraryRoot } from '../tabs';
  import type { AccessChecks } from './access.svelte';
  import AccessPill from './AccessPill.svelte';
  import CheckButton from './CheckButton.svelte';
  import ProbeResult from './ProbeResult.svelte';
  import { nameOf } from './status';

  let {
    access,
    server,
    library,
    fallbackFocus
  }: {
    fallbackFocus: () => HTMLElement | null;
    access: AccessChecks;
    server: ServerAdminInfo;
    library: LibraryRoot;
  } = $props();
  let selected = $state<string>(untrack(() => library));
  let mode = $state('compose');
  const roots = $derived(access.configured(server));
  const root = $derived(roots.find((item) => item === selected) ?? library);
  const check = $derived(access[root]);
  const read = $derived(check.report?.preliminary.access);
  const readable = $derived(
    !read || read === 'inconclusive'
      ? undefined
      : read === 'appears_writable' || read === 'read_only'
  );
  const found = $derived(readable || read === 'unreadable' ? true : readable);
  const probe = $derived(check.report?.last_probe);
  const writable = $derived(
    check.testing || check.failed || probe?.failure?.reason === 'probe_unsupported'
      ? undefined
      : probe?.writable
  );
  const music = $derived(root === 'music');
  const methods = $derived([
    {
      key: 'compose',
      label: m.guide_compose(),
      file: 'deploy/docker-compose.override.yml',
      value: `services:
  melodico:
    volumes:
      - type: bind
        source: ${music ? '${MUSIC_DIR:?MUSIC_DIR}' : '/srv/audiobooks'}
        target: /${root}
        read_only: false
        bind:
          create_host_path: false`,
      command: 'docker compose up -d',
      hint: m.access_compose()
    },
    {
      key: 'linux',
      label: m.guide_linux(),
      file: 'sudo systemctl edit melodico',
      value: `[Service]
ReadWritePaths=-/srv/${root}`,
      command: 'sudo systemctl restart melodico',
      hint: m.access_linux()
    },
    {
      key: 'nixos',
      label: m.guide_nixos(),
      file: 'configuration.nix',
      value: `services.melodico.writableLibraries = [ "${root}" ];`,
      command: 'sudo nixos-rebuild switch',
      hint: m.access_nixos()
    }
  ]);
</script>

<GuideSheet
  {fallbackFocus}
  title={music ? m.access_title_music() : m.access_title_books()}
  label={m.storage_guide() + ' · ' + nameOf(library)}
  onopen={() => {
    selected = library;
    mode = 'compose';
  }}
>
  {#snippet trigger()}{m.storage_guide()}{/snippet}
  {#snippet pill()}<AccessPill {check} />{/snippet}
  {#if roots.length > 1}
    <Tabs.Root bind:value={selected}>
      <Tabs.List class="guide-services" aria-label={m.settings_library()}>
        {#each roots as item (item)}
          <Tabs.Trigger value={item}>{nameOf(item)}</Tabs.Trigger>
        {/each}
      </Tabs.List>
      {#each roots as item (item)}
        <Tabs.Content value={item}>
          {#if root === item}{@render instructions()}{/if}
        </Tabs.Content>
      {/each}
    </Tabs.Root>
  {:else}
    {@render instructions()}
  {/if}
</GuideSheet>

{#snippet instructions()}
  <ol>
    <li>{m.access_step_1()}</li>
    <li>{m.access_step_2()}</li>
    <li>{m.access_step_3()}</li>
  </ol>
  <Tabs.Root bind:value={mode}>
    <header>
      <h3>{m.access_where()}</h3>
      <Tabs.List class="install" aria-label={m.guide_installation()}>
        {#each methods as method (method.key)}
          <Tabs.Trigger value={method.key}>{method.label}</Tabs.Trigger>
        {/each}
      </Tabs.List>
    </header>
    {#each methods as method (method.key)}
      <Tabs.Content value={method.key}>
        {#if method.key === mode}
          <div class="examples">
            <GuideCode value={method.value} file={method.file} name={method.file} />
            <p>{method.hint}</p>
            <GuideCode value={method.command} name={method.command} />
          </div>
        {/if}
      </Tabs.Content>
    {/each}
  </Tabs.Root>
  <section>
    <h3>{m.guide_server()}</h3>
    <dl>
      <div class:ok={found} class:problem={found === false}>
        <dt>{@render mark(found)}{found ? m.access_found() : m.access_path()}</dt>
        <dd><bdi>{server[`${root}_dir`]?.path}</bdi></dd>
      </div>
      <div class:ok={readable} class:problem={readable === false}>
        <dt>{@render mark(readable)}{m.access_read()}</dt>
        <dd>
          {readable === undefined
            ? m.storage_state_unknown()
            : readable
              ? m.storage_test_ok()
              : m.storage_test_failed()}
        </dd>
      </div>
      <div class:ok={writable} class:problem={writable === false}>
        <dt>{@render mark(writable)}{m.storage_test()}</dt>
        <dd><ProbeResult {check} /></dd>
      </div>
    </dl>
    <div><CheckButton {check} primary /></div>
    <p>{m.access_note()}</p>
  </section>
{/snippet}

{#snippet mark(available: boolean | undefined)}
  <span class="mark">
    <Icon name={available === undefined ? 'minus' : available ? 'check' : 'close'} size={12} />
  </span>
{/snippet}

<style>
  h3,
  ol,
  dl,
  dd,
  p {
    margin: 0;
  }
  h3 {
    font-size: var(--font-size-lg);
    font-weight: 600;
  }
  ol {
    display: grid;
    gap: 14px;
    padding: 0;
    counter-reset: step;
    margin-bottom: 22px;
  }
  li {
    display: flex;
    gap: 14px;
    counter-increment: step;
    line-height: 1.5;
  }
  li::before {
    content: counter(step);
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    flex: none;
    background: var(--surface-elevated);
    color: var(--accent);
    border-radius: 50%;
    font-size: var(--font-size-md);
    font-weight: 700;
  }
  header,
  dl div {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
  }
  header :global(.install) {
    display: flex;
    flex-wrap: wrap;
    gap: 2px;
    max-width: 100%;
    border: 1px solid var(--white-12);
    border-radius: var(--radius-3xl);
    padding: 3px;
  }
  .examples,
  section,
  dl {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .examples {
    margin-top: 10px;
  }
  section {
    margin-top: 22px;
    padding-top: 18px;
    border-top: 1px solid var(--white-07);
  }
  dl div {
    align-items: baseline;
    font-size: var(--font-size-md);
  }
  dt {
    display: flex;
    align-items: center;
    gap: 10px;
    color: var(--text);
  }
  .mark {
    display: grid;
    place-items: center;
    flex: none;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    color: var(--on-accent);
    background: var(--text-muted);
  }
  .ok {
    color: #a7f3d0;
  }
  .ok .mark {
    background: var(--success);
  }
  .problem {
    color: var(--danger-text);
  }
  .problem .mark {
    background: var(--danger);
  }
  dd {
    overflow-wrap: anywhere;
    flex: 1;
    text-align: right;
    min-width: 6rem;
  }
  p {
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }
</style>
