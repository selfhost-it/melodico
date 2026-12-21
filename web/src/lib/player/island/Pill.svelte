<script lang="ts">
  import type { Snippet } from 'svelte';
  import Icon from '../../components/Icon.svelte';

  let {
    label,
    expanded,
    progress,
    actionLabel,
    actionIcon,
    onopen,
    onaction,
    art,
    text,
    end,
    describeEnd = false,
    opener = $bindable(),
    padding = '0 8px 0 5px'
  }: {
    label: string;
    expanded: boolean;
    progress: number | null;
    actionLabel: string;
    actionIcon: 'play' | 'pause' | 'stop';
    onopen: () => void;
    onaction: () => void;
    art: Snippet;
    text: Snippet;
    end?: Snippet;
    describeEnd?: boolean;
    opener?: HTMLButtonElement;
    padding?: string;
  } = $props();
  const id = $props.id();
</script>

<div class="pill" class:expanded>
  {#if progress !== null}
    <span class="fill" aria-hidden="true">
      <span style:width="{100 * Math.max(0, Math.min(1, progress))}%"></span>
    </span>
  {/if}
  <button
    bind:this={opener}
    {id}
    aria-describedby={describeEnd ? id + '-description' : undefined}
    type="button"
    class="open"
    style:padding
    aria-label={label}
    aria-expanded={expanded}
    aria-controls="player-panel"
    onclick={onopen}
  >
    {@render art()}
    <span class="text">{@render text()}</span>
    {#if end && !describeEnd}<span class="end">{@render end()}</span>{/if}
  </button>
  {#if end && describeEnd}
    <!-- The chapter count describes the button separately from the chapter and book titles.
         A native label keeps the whole count clickable. -->
    <label class="end" for={id} id="{id}-description">{@render end()}</label>
  {/if}
  <button
    class="action"
    type="button"
    aria-label={actionLabel}
    aria-keyshortcuts="Space"
    onclick={onaction}
  >
    <Icon name={actionIcon} size={18} filled />
  </button>
</div>

<style>
  .pill {
    position: relative;
    display: flex;
    align-items: center;
    box-sizing: border-box;
    width: 440px;
    max-width: 100%;
    height: 44px;
    padding-right: 2px;
    border-radius: var(--radius-full);
    background: var(--surface-island);
    box-shadow: var(--island-edge);
    overflow: hidden;
    transition:
      transform 0.2s ease,
      background 0.2s ease;
  }

  .expanded {
    background: var(--surface-elevated);
  }

  .pill:has(.open:hover, label:hover) {
    transform: scale(1.03);
  }

  .fill {
    position: absolute;
    inset: 0;
  }

  .fill span {
    display: block;
    height: 100%;
    border-radius: var(--radius-full);
    background: linear-gradient(
      90deg,
      color-mix(in srgb, var(--accent) 3%, transparent),
      color-mix(in srgb, var(--accent) 20%, transparent)
    );
  }

  button {
    position: relative;
    display: flex;
    align-items: center;
    padding: 0;
    border: 0;
    border-radius: var(--radius-full);
    background: transparent;
    color: var(--text);
    font: inherit;
    cursor: pointer;
  }

  button:focus-visible {
    outline-offset: -2px;
  }

  .open {
    flex: 1;
    gap: 10px;
    min-width: 0;
    height: 100%;
  }

  .text {
    min-width: 0;
    overflow: hidden;
    font-size: var(--font-size-md);
    color: var(--text-muted);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .text :global(strong) {
    color: var(--text);
  }

  .end {
    flex: none;
    margin-left: auto;
  }

  label.end {
    position: relative;
    display: flex;
    align-items: center;
    height: 100%;
    padding-right: 10px;
    cursor: pointer;
  }

  .action {
    flex: none;
    justify-content: center;
    width: 38px;
    height: 38px;
  }

  .action:hover {
    background: var(--white-08);
  }

  @media (max-width: 600px) {
    .pill {
      width: auto;
    }
    .text,
    .pill .end {
      display: none;
    }
  }
</style>
