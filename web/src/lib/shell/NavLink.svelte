<script lang="ts">
  import Badge from '../components/Badge.svelte';
  import Cover from '../components/Cover.svelte';
  import Icon from '../components/Icon.svelte';
  import type { IconName } from '../components/icons';

  /**
   * A link of the sidebar. It is the current page on its path and below it ('/' only on itself). In the
   * collapsed sidebar only the icon shows: the label stays for screen readers and in the tooltip.
   */
  let {
    href,
    icon,
    cover,
    label,
    current,
    sub = false,
    badge,
    collapsed = false
  }: {
    href: string;
    icon?: IconName;
    cover?: string;
    label: string;
    current: boolean;
    sub?: boolean;
    badge?: string;
    collapsed?: boolean;
  } = $props();
</script>

<!-- eslint-disable svelte/no-navigation-without-resolve -- the sidebar resolves every href -->
<a
  {href}
  class="nav-link"
  class:playlist={!icon}
  class:sub
  class:current
  aria-current={current ? 'page' : undefined}
  title={collapsed ? label : undefined}
>
  {#if icon}
    <Icon name={icon} size={sub ? 16 : 20} />
  {:else}
    <Cover src={cover} seed={label} />
  {/if}
  <span class={collapsed ? 'visually-hidden' : 'label'}>{label}</span>
  {#if badge && !collapsed}<Badge>{badge}</Badge>{/if}
  {#if icon && current && !collapsed}<span class="dot" aria-hidden="true"></span>{/if}
</a>

<!-- eslint-enable svelte/no-navigation-without-resolve -->

<style>
  .nav-link {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 40px;
    line-height: 20px;
    box-sizing: border-box;
    padding: 10px 12px;
    border-radius: var(--radius-lg);
    color: var(--text-3);
    text-decoration: none;
    font-weight: 500;
  }

  .playlist {
    flex: none;
    min-height: 44px;
    padding-block: 8px;
  }

  .playlist :global(.cover) {
    flex: 0 0 28px;
    width: 28px;
    height: 28px;
    border-radius: 7px;
    box-shadow: none;
  }

  .playlist :global(.badge) {
    flex: none;
    margin-left: auto;
  }

  .sub {
    gap: 10px;
    min-height: 36px;
    padding: 8px 12px 8px 40px;
    /* The group clips its contents during the opening transition. */
    outline-offset: -2px;
  }

  .sub :global(svg) {
    color: var(--text-subtle);
  }

  .sub.current :global(svg) {
    color: var(--accent);
  }

  .nav-link:not(.current):hover {
    background: var(--white-06);
    color: var(--text-strong);
    text-decoration: none;
  }

  .nav-link.current {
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
