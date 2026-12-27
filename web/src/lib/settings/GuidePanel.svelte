<script lang="ts">
  import { Tabs } from 'bits-ui';
  import Icon from '../components/Icon.svelte';
  import { m } from '../paraglide/messages';
  import { serverQuery } from '../shell/session';
  import CheckAgain from './CheckAgain.svelte';
  import GuideCode from './GuideCode.svelte';
  import { checks, environment, publicAddress, steps } from './guide';
  import { connectionMessage, type Connection } from './services';
  import type { connectionsQuery } from './settings';

  let {
    connection,
    connections,
    mode = $bindable()
  }: {
    connection: Connection;
    connections: ReturnType<typeof connectionsQuery>;
    mode: string;
  } = $props();
  const server = serverQuery();
  const url = $derived(server.data?.public_url);
  const address = $derived(publicAddress(url, location.origin));
  const methods = $derived([
    {
      key: 'compose',
      label: m.guide_compose(),
      file: 'deploy/melodico.env',
      command: 'docker compose up -d'
    },
    {
      key: 'linux',
      label: m.guide_linux(),
      file: '/etc/melodico/melodico.env',
      command: 'sudo systemctl restart melodico'
    },
    {
      key: 'nixos',
      label: m.guide_nixos(),
      file: m.guide_nixos_file(),
      command: 'sudo systemctl restart melodico'
    }
  ]);
  const id = $props.id();
</script>

{#if connection.state === 'error'}
  <p role="alert">{connectionMessage(connection)}</p>
{/if}
<ol role="list">
  {#each steps(connection.name, address) as step, i (i)}
    <li>
      <span class="number" aria-hidden="true">{i + 1}</span>
      <div>
        {step.text}
        {#if step.code}
          <GuideCode value={step.code} name={step.code} />
        {/if}
      </div>
    </li>
  {/each}
</ol>
<Tabs.Root bind:value={mode}>
  <header>
    <h3>{m.guide_where()}</h3>
    <Tabs.List class="install" aria-label={m.guide_installation()}>
      {#each methods as method (method.key)}
        <Tabs.Trigger value={method.key}>{method.label}</Tabs.Trigger>
      {/each}
    </Tabs.List>
  </header>
  {#each methods as method (method.key)}
    <Tabs.Content value={method.key}>
      {#if mode === method.key}
        <div class="examples">
          <GuideCode
            name={m.guide_variables()}
            value={environment(connection, address)}
            file={method.file}
          />
          {#if method.key === 'nixos'}
            <p>{m.guide_nixos_rebuild()}</p>
          {/if}
          <p>{m.guide_restart()}</p>
          <GuideCode name={method.command} value={method.command} />
        </div>
      {/if}
    </Tabs.Content>
  {/each}
</Tabs.Root>
<section aria-labelledby={id}>
  <h3 {id}>{m.guide_server()}</h3>
  <ul aria-live="polite" aria-busy={connections.isFetching}>
    {#each checks(connection, url) as row (row.name)}
      <li class:ok={row.ok}>
        <span class="mark"><Icon name={row.ok ? 'check' : 'close'} size={12} /></span>
        <code>{row.name}</code>
        <span>{row.status}</span>
      </li>
    {/each}
  </ul>
  <CheckAgain {connections} primary />
  <p>{m.guide_secrets()}</p>
</section>

<style>
  p,
  h3,
  ol,
  ul {
    margin: 0;
  }
  [role='alert'] {
    padding: 12px 14px;
    background: var(--danger-bg);
    color: var(--danger-text);
    border: 1px solid var(--danger-border);
    border-radius: var(--radius-xl);
    overflow-wrap: anywhere;
    margin-bottom: var(--space-4);
  }
  h3 {
    font: 600 var(--font-size-lg)/1.4 var(--font-ui);
  }
  ol,
  ul {
    list-style: none;
    padding: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr);
  }
  ol {
    gap: 14px;
    margin-bottom: 22px;
  }
  li {
    display: flex;
    gap: 14px;
  }
  .number,
  .mark {
    display: grid;
    place-items: center;
    flex: none;
    border-radius: 50%;
  }
  .number {
    width: 28px;
    height: 28px;
    background: var(--surface-elevated);
    color: var(--accent);
    font-size: var(--font-size-md);
    font-weight: 700;
  }
  li div {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    min-width: 0;
    flex: 1;
    padding-top: 4px;
    line-height: 1.5;
  }
  header {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: var(--space-3);
    flex-wrap: wrap;
  }
  header :global(.install) {
    display: inline-flex;
    max-width: 100%;
    gap: 2px;
    border-radius: var(--radius-full);
    border: 1px solid var(--white-12);
    padding: 3px;
  }
  .examples,
  section {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  .examples {
    margin-top: 10px;
  }
  .examples p {
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }
  section {
    margin-top: 22px;
    padding-top: 18px;
    border-top: 1px solid var(--white-07);
  }
  ul {
    gap: 6px;
  }
  ul li {
    align-items: center;
    gap: 10px;
    font-size: var(--font-size-md);
    color: var(--danger-text);
  }
  .mark {
    width: 18px;
    height: 18px;
    background: var(--danger);
    color: var(--on-accent);
  }
  .ok {
    color: #a7f3d0;
  }
  .ok .mark {
    background: var(--success);
  }
  code {
    color: var(--text);
    font: var(--font-size-sm)/1.4 var(--font-mono);
    overflow-wrap: anywhere;
    flex: 1;
  }
  li span:last-child {
    text-align: right;
    max-width: 40%;
  }
  section p {
    color: var(--text-subtle);
    font-size: var(--font-size-sm);
  }
</style>
