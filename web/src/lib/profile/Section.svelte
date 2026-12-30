<script lang="ts">
  import type { Snippet } from 'svelte';

  import Icon from '../components/Icon.svelte';
  import type { IconName } from '../components/icons';

  let {
    title,
    icon,
    tools,
    avatar,
    meta,
    spacious = false,
    element = $bindable(),
    children
  }: {
    title: string;
    icon?: IconName;
    tools?: Snippet;
    avatar?: Snippet;
    meta?: string;
    spacious?: boolean;
    element?: HTMLElement;
    children?: Snippet;
  } = $props();

  const id = $props.id();
</script>

<section bind:this={element} aria-labelledby={id} class:spacious>
  <div class="heading" class:withTools={!!tools}>
    <div class="title" class:withIcon={!!icon}>
      {#if icon}<Icon name={icon} />{/if}
      {@render avatar?.()}
      <div>
        <h2 {id}>{title}</h2>
        {#if meta}<p>{meta}</p>{/if}
      </div>
    </div>
    {@render tools?.()}
  </div>
  {@render children?.()}
</section>

<style>
  section {
    display: flex;
    flex-direction: column;
    min-width: 0;
    gap: var(--space-4);
    padding: var(--space-5);
    border: 1px solid var(--white-07);
    border-radius: var(--radius-panel);
    background: var(--surface-raised);
  }

  .spacious {
    gap: var(--space-5);
  }
  .heading,
  .title {
    display: flex;
    gap: 14px;
    align-items: center;
  }
  .withTools {
    justify-content: space-between;
    flex-wrap: wrap;
  }
  .withIcon {
    gap: 10px;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .withIcon :global(svg) {
    flex: none;
    color: var(--text-2);
  }
  p {
    margin: 2px 0 0;
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }

  h2 {
    font-family: var(--font-display);
    letter-spacing: var(--tracking-display);
    margin: 0;
    font-size: var(--font-size-h4);
    line-height: 1.1;
  }
</style>
