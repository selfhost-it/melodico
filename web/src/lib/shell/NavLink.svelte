<script lang="ts">
  import { page } from '$app/state';
  import Badge from '../components/Badge.svelte';
  import Icon from '../components/Icon.svelte';
  import type { IconName } from '../components/icons';

  /**
   * A link of the sidebar. It is the current page on its path and below it ('/' only on itself). In the
   * collapsed sidebar only the icon shows: the label stays for screen readers and in the tooltip.
   */
  let {
    href,
    icon,
    label,
    badge,
    collapsed = false
  }: {
    href: string;
    icon: IconName;
    label: string;
    badge?: string;
    collapsed?: boolean;
  } = $props();

  const path = $derived(page.url.pathname);
  const current = $derived(path === href || (href !== '/' && path.startsWith(`${href}/`)));
</script>

<!-- eslint-disable svelte/no-navigation-without-resolve -- the sidebar resolves every href -->
<a
  {href}
  class="nav-link"
  class:current
  aria-current={current ? 'page' : undefined}
  title={collapsed ? label : undefined}
>
  <Icon name={icon} />
  <span class={collapsed ? 'visually-hidden' : 'label'}>{label}</span>
  {#if badge && !collapsed}<Badge>{badge}</Badge>{/if}
  {#if current && !collapsed}<span class="dot" aria-hidden="true"></span>{/if}
</a>

<!-- eslint-enable svelte/no-navigation-without-resolve -->

<style>
  .nav-link {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: var(--control-height);
    box-sizing: border-box;
    padding: 10px 12px;
    border-radius: var(--radius-lg);
    color: var(--text-3);
    font-weight: 500;
  }

  .nav-link:hover {
    background: var(--white-06);
    color: var(--text-strong);
    text-decoration: none;
  }

  .current {
    background: var(--white-08);
    color: var(--text-strong);
    font-weight: 600;
  }

  :global(.collapsed) .nav-link {
    justify-content: center;
    padding-inline: 0;
  }

  .label {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .dot {
    flex: none;
    width: 6px;
    height: 6px;
    margin-left: auto;
    border-radius: 50%;
    background: var(--accent);
  }
</style>
