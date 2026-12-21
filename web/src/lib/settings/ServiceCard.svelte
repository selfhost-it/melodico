<script lang="ts">
  import { m } from '../paraglide/messages';
  import GuideDrawer from './GuideDrawer.svelte';
  import type { connectionsQuery } from './settings';
  import { states, type Service } from './services';

  let { card, connections }: { card: Service; connections: ReturnType<typeof connectionsQuery> } =
    $props();
  const id = $props.id();
</script>

<article class={card.state} aria-labelledby={id}>
  <header>
    <span class="dot"></span>
    <h3 {id}>{card.title}</h3>
    <span class="pill">{states[card.state]()}</span>
  </header>
  <p>{card.message}</p>
  <footer>
    <span>{card.detail}</span>
    {#if connections.data?.some((item) => item.name === card.id)}
      <GuideDrawer
        {connections}
        service={card.id}
        label={card.state === 'not_configured' ? m.guide_how() : m.guide_short()}
      />
    {/if}
  </footer>
</article>

<style>
  article {
    --dot: #5a5a66;
    --halo: var(--white-04);
    --pill: var(--white-06);
    --label: var(--text-muted);
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    padding: var(--space-4);
    border-radius: var(--radius-3xl);
    background: var(--surface-raised);
    border: 1px solid var(--white-07);
    color: var(--text-subtle);
    overflow-wrap: anywhere;
  }

  .ok {
    --dot: var(--success);
    --halo: rgba(52, 211, 153, 0.15);
    --pill: rgba(52, 211, 153, 0.12);
    --label: #a7f3d0;
    border-color: rgba(52, 211, 153, 0.22);
    color: var(--text-3);
  }

  .error {
    --dot: var(--danger);
    --halo: rgba(255, 138, 101, 0.15);
    --pill: rgba(255, 138, 101, 0.14);
    --label: var(--danger-text);
    background: color-mix(in srgb, var(--danger) 6%, var(--surface-raised));
    border-color: rgba(255, 138, 101, 0.35);
    color: var(--danger-text);
  }

  header,
  footer {
    display: flex;
    align-items: center;
    gap: var(--space-3);
  }

  .dot {
    flex: none;
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: var(--dot);
    box-shadow: 0 0 0 4px var(--halo);
  }

  h3,
  p {
    flex: 1;
    margin: 0;
  }
  h3 {
    font: inherit;
    font-weight: 600;
    line-height: 1.25;
    color: var(--text);
  }
  .pill {
    padding: 3px 9px;
    border-radius: var(--radius-full);
    background: var(--pill);
    font-size: var(--font-size-xs);
    font-weight: 700;
    color: var(--label);
  }
  p {
    font-size: var(--font-size-md);
  }
  footer {
    flex-wrap: wrap;
    justify-content: space-between;
    gap: var(--space-2);
    font-size: var(--font-size-sm);
    color: var(--text-subtle);
  }
</style>
