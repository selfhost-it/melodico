<script lang="ts">
  import Icon from '../components/Icon.svelte';
  import { m } from '../paraglide/messages';
  import CheckAgain from '../settings/CheckAgain.svelte';
  import GuideDrawer from '../settings/GuideDrawer.svelte';
  import { oidcCallback, publicAddress } from '../settings/guide';
  import { connectionMessage } from '../settings/services';
  import type { connectionsQuery, ServerAdminInfo } from '../settings/settings';

  let {
    connections,
    linked,
    oidc,
    publicUrl
  }: {
    connections: ReturnType<typeof connectionsQuery>;
    linked: number;
    oidc: ServerAdminInfo['oidc'];
    publicUrl?: string | null;
  } = $props();
  const address = $derived(publicAddress(publicUrl));
  const connection = $derived(connections.data?.find((c) => c.name === 'oidc'));
  const [before, verified, after] = $derived(m.users_oidc_rule().split('**'));
  const states = {
    ok: m.users_connection_ok,
    error: m.users_connection_failed,
    not_configured: m.connection_not_configured
  };
</script>

<section aria-labelledby="oidc-title">
  <header>
    <span class="icon"><Icon name="key" size={20} /></span>
    <div>
      <h2 id="oidc-title">{m.users_oidc_title()}</h2>
      <p>{m.users_oidc_hint()}</p>
    </div>
    {#if connection}
      <span class={['pill', connection.state]}>{states[connection.state]()}</span>
    {/if}
  </header>
  {#if connection?.state === 'error'}
    <p role="alert">{connectionMessage(connection)}</p>
  {/if}
  <dl>
    <div>
      <dt>{m.users_issuer()}</dt>
      <dd>{oidc?.issuer_url ?? m.users_unset()}</dd>
    </div>
    <div>
      <dt>{m.users_client()}</dt>
      <dd>{oidc?.client_id ?? m.users_unset()}</dd>
    </div>
    <div>
      <dt>{m.users_callback()}</dt>
      <dd>{address ? oidcCallback(address) : m.users_public_url_required()}</dd>
    </div>
    <div>
      <dt>{m.users_linked_label()}</dt>
      <dd>{linked ? m.users_linked_count({ count: linked }) : m.users_linked_none()}</dd>
    </div>
  </dl>
  <p>{before}<strong>{verified}</strong>{after}</p>
  <footer>
    <GuideDrawer {connections} service="oidc" icon="book" />
    <CheckAgain {connections} />
  </footer>
</section>

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: 18px;
    padding: 20px;
    border: 1px solid var(--white-07);
    border-radius: var(--radius-panel);
    background: var(--surface-raised);
    overflow-wrap: anywhere;
  }
  header,
  footer,
  dl {
    display: flex;
    flex-wrap: wrap;
    gap: 12px;
    align-items: center;
  }
  .icon {
    display: grid;
    place-items: center;
    width: 40px;
    height: 40px;
    border-radius: var(--radius-xl);
    color: var(--accent);
    background: var(--white-04);
  }
  header div {
    flex: 1 1 200px;
  }
  h2 {
    margin: 0;
    font: 700 var(--font-size-h4)/1.1 var(--font-display);
    letter-spacing: var(--tracking-display);
  }
  p {
    margin: 0;
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }
  strong {
    color: var(--text-2);
    font-weight: 600;
  }
  .pill {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: var(--font-size-sm);
    font-weight: 600;
    padding: 4px 10px;
    border-radius: var(--radius-full);
    background: var(--white-06);
    color: var(--text-muted);
  }
  .pill::before {
    content: '';
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: currentColor;
  }
  .ok {
    background: rgb(52 211 153 / 15%);
    color: var(--success);
  }
  .error,
  [role='alert'] {
    background: var(--danger-bg);
    color: var(--danger-text);
  }
  [role='alert'] {
    border: 1px solid var(--danger-border);
    padding: 12px 14px;
    border-radius: var(--radius-xl);
  }
  dl {
    margin: 0;
    gap: 14px 32px;
    justify-content: space-between;
    align-items: start;
  }
  dl div {
    min-width: 0;
  }
  dt {
    font-size: var(--font-size-sm);
    color: var(--text-muted);
  }
  dd {
    margin: 4px 0 0;
    font-weight: 600;
  }
  dl div:not(:last-child) dd {
    font-family: var(--font-mono);
  }
  footer :global(.guide-trigger) {
    min-height: 44px;
    font-size: var(--font-size-base);
    padding-inline: 20px;
  }
</style>
