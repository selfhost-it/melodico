<script lang="ts">
  import Icon from '../components/Icon.svelte';
  import type { IconName } from '../components/icons';
  import { m } from '../paraglide/messages';

  /**
   * The state of the connection to a service: grey "Da configurare" with the variables to
   * set, a green tick when the check works, a red cross with the error when it fails. The state is in
   * an icon and in text, never in the colour alone. The AI providers reuse it.
   */
  let {
    label,
    state,
    variables,
    optional = [],
    message
  }: {
    label: string;
    state: 'not_configured' | 'ok' | 'error';
    variables: string[];
    /** Variables a setup may add, as the credentials of a proxy in front of Ollama. */
    optional?: string[];
    message: string | null;
  } = $props();

  const icon: Record<typeof state, IconName> = {
    ok: 'check',
    error: 'close',
    not_configured: 'alert'
  };
  const text = $derived(
    state === 'ok'
      ? m.connection_ok()
      : state === 'error'
        ? m.connection_error()
        : m.connection_not_configured()
  );
</script>

<div class={['connection', state]}>
  <span class="dot"><Icon name={icon[state]} size={14} /></span>
  <div class="text">
    <p class="line"><span class="label">{label}</span><span class="state">{text}</span></p>
    {#if state === 'error' && message}
      <p class="detail message">{message}</p>
    {:else if state === 'not_configured'}
      <p class="detail">{m.connection_variables()}</p>
      <ul class="variables">
        {#each variables as variable (variable)}
          <li><code>{variable}</code></li>
        {/each}
      </ul>
      {#if optional.length}
        <p class="detail">{m.connection_optional_variables()}</p>
        <ul class="variables">
          {#each optional as variable (variable)}
            <li><code>{variable}</code></li>
          {/each}
        </ul>
      {/if}
    {/if}
  </div>
</div>

<style>
  .connection {
    display: flex;
    gap: var(--space-3);
    align-items: flex-start;
  }

  .dot {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 22px;
    height: 22px;
    border-radius: 50%;
    background: var(--white-07);
    color: var(--text-muted);
  }

  .ok .dot {
    background: color-mix(in srgb, var(--success) 18%, transparent);
    color: var(--success);
  }

  .error .dot {
    background: var(--danger-bg);
    color: var(--danger);
  }

  .text {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    min-width: 0;
  }

  p {
    margin: 0;
  }

  .line {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1) var(--space-3);
  }

  .label {
    font-weight: 600;
  }

  .state {
    color: var(--text-muted);
  }

  .ok .state {
    color: var(--success);
  }

  .error .state {
    color: var(--danger-text);
  }

  .detail,
  .variables {
    color: var(--text-muted);
  }

  .variables {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1) var(--space-3);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .message {
    overflow-wrap: anywhere;
  }

  code {
    display: inline-block;
    overflow-wrap: anywhere;
    font-family: var(--font-mono);
    font-size: 0.9em;
  }
</style>
