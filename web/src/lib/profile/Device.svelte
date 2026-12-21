<script lang="ts">
  import type { Snippet } from 'svelte';
  import Icon from '../components/Icon.svelte';

  let {
    icon,
    name,
    meta,
    badge,
    children
  }: {
    icon: 'phone' | 'desktop' | 'key';
    name: string;
    meta: string;
    badge?: string;
    children: Snippet;
  } = $props();
</script>

<li>
  <span class="icon" class:key={icon === 'key'} class:warning={!!badge}>
    <Icon name={icon} size={18} />
  </span>
  <span class="text">
    <strong>
      {name}
      {#if badge}<span class="badge">{badge}</span>{/if}
    </strong>
    <span class="meta">{meta}</span>
  </span>
  {@render children()}
</li>

<style>
  li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 12px;
    padding: 10px 12px;
    border-radius: var(--radius-xl);
    background: rgba(255, 255, 255, 0.03);
  }
  li:not(:first-child) {
    margin-top: 6px;
  }
  .icon {
    display: grid;
    color: var(--text-muted);
  }
  .key {
    color: var(--accent);
  }
  .warning {
    color: var(--danger-text);
  }
  .text {
    flex: 1 1 9rem;
    min-width: 0;
    display: flex;
    flex-direction: column;
    overflow-wrap: anywhere;
  }
  strong {
    font-weight: 600;
  }
  .badge {
    display: inline-block;
    background: var(--danger-bg);
    color: var(--danger-text);
    border-radius: var(--radius-full);
    font-size: var(--font-size-sm);
    padding: 2px 10px;
  }
  .meta {
    font-size: var(--font-size-sm);
    color: var(--text-subtle);
  }
  li :global(.btn) {
    min-height: 36px;
    padding: 0 14px;
    font-size: var(--font-size-md);
    margin-left: auto;
  }
</style>
