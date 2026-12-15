<script lang="ts">
  import Cover from './Cover.svelte';
  import type { MenuHeader } from './menu';

  /** The head of a menu: the menu's name already says what it acts on, so readers skip it. */
  let { header }: { header: MenuHeader } = $props();
</script>

<div class="menu-head" aria-hidden="true">
  {#if header.cover !== undefined}
    <span class="menu-head-cover">
      <Cover src={header.cover ?? undefined} seed={header.title} />
    </span>
  {/if}
  <span class="menu-head-text">
    <span class="menu-head-title">{header.title}</span>
    {#if header.subtitle}<span class="menu-head-subtitle">{header.subtitle}</span>{/if}
  </span>
</div>
