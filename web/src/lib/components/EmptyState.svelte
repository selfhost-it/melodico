<script lang="ts">
  import type { Snippet } from 'svelte';
  import Icon from './Icon.svelte';
  import type { IconName } from './icons';

  /** What a page shows when it has nothing to list, with an optional action. */
  let {
    icon,
    title,
    description,
    action
  }: { icon: IconName; title: string; description?: string; action?: Snippet } = $props();
</script>

<div class="empty">
  <span class="icon"><Icon name={icon} size={28} /></span>
  <h2>{title}</h2>
  {#if description}<p>{description}</p>{/if}
  {@render action?.()}
</div>

<style>
  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--space-3);
    padding: var(--space-14) var(--space-6);
    text-align: center;
  }

  .icon {
    display: grid;
    place-items: center;
    width: 64px;
    height: 64px;
    border-radius: 50%;
    background: var(--white-06);
    color: var(--text-3);
  }

  h2 {
    margin: 0;
    font-size: var(--font-size-h4);
  }

  p {
    max-width: 36rem;
    margin: 0;
    color: var(--text-muted);
  }
</style>
