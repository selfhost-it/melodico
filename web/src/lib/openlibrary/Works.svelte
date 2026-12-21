<script lang="ts">
  import { onMount } from 'svelte';
  import Cover from '../components/Cover.svelte';
  import { m } from '../paraglide/messages';
  import { move } from '../deezer/deezer';
  import { coverUrl, metaOf, type Work } from './openlibrary';

  let {
    results,
    picked = $bindable(0),
    oncontinue,
    focus = false
  }: {
    results: Work[];
    picked?: number;
    oncontinue: () => void;
    focus?: boolean;
  } = $props();

  const radios: HTMLButtonElement[] = $state([]);

  export function focusPicked() {
    radios[picked]?.focus();
  }

  onMount(() => {
    if (focus) focusPicked();
  });

  function keydown(event: KeyboardEvent) {
    if (event.key === 'Enter') {
      event.preventDefault();
      oncontinue();
      return;
    }
    const next = move(picked, event.key, results.length);
    if (next === undefined) return;
    event.preventDefault();
    picked = next;
    radios[next]?.focus();
  }
</script>

<div class="results" role="radiogroup" aria-label={m.openlibrary_results()}>
  {#each results as found, i (i)}
    <button
      type="button"
      role="radio"
      class="result"
      aria-checked={i === picked}
      tabindex={i === picked ? 0 : -1}
      bind:this={radios[i]}
      onclick={() => (picked = i)}
      onkeydown={keydown}
    >
      <span class="cover">
        <Cover
          ratio="56 / 80"
          src={found.cover_id ? coverUrl(found.cover_id, 128) : undefined}
          seed={found.title}
        />
      </span>
      <span class="text">
        <span class="title">{found.title}</span>
        {#if found.subtitle}<span class="artist">{found.subtitle}</span>{/if}
        <span class="artist">{found.authors.map((author) => author.name).join(', ')}</span>
        <span class="meta">{metaOf(found)}</span>
      </span>
      <span class="dot" aria-hidden="true"></span>
    </button>
  {/each}
</div>

<style>
  .results {
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
  }

  .result {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 10px 14px 10px 10px;
    border: 1px solid var(--white-08);
    border-radius: 14px;
    background: transparent;
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .result[aria-checked='true'] {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 10%, var(--surface-raised));
  }

  .cover {
    flex: 0 0 56px;
    --radius-xl: 8px;
    --shadow-card: none;
  }

  .text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
    overflow-wrap: anywhere;
  }

  .title {
    font-size: 15px;
    font-weight: 600;
  }
  .artist {
    color: var(--text-2);
    font-size: 13px;
  }
  .meta {
    color: var(--text-muted);
    font-size: 12px;
  }
  .dot {
    flex: none;
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    box-sizing: border-box;
    border: 2px solid var(--white-18);
    border-radius: 50%;
  }

  [aria-checked='true'] .dot {
    border-color: var(--accent);
  }

  [aria-checked='true'] .dot::after {
    content: '';
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: var(--accent);
  }

  @media (max-width: 640px) {
    .cover {
      flex-basis: 44px;
    }
    .result {
      gap: 10px;
    }
  }
</style>
