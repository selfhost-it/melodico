<script lang="ts">
  import { onMount } from 'svelte';
  import Cover from '../components/Cover.svelte';
  import { m } from '../paraglide/messages';
  import { coverOf, metaOf, move, tone, type Found } from './deezer';

  /**
   * The albums found: a radio group, the best match first. The arrows choose, Enter
   * continues with the chosen one (`oncontinue`). `files` counts the tracks of the album of the
   * library. With `focus`, the chosen one takes the focus when the list shows.
   */
  let {
    results,
    files,
    picked = $bindable(0),
    oncontinue,
    focus = false
  }: {
    results: Found[];
    files: number;
    picked?: number;
    oncontinue: () => void;
    focus?: boolean;
  } = $props();

  const radios: HTMLButtonElement[] = $state([]);

  onMount(() => {
    if (focus) radios[picked]?.focus();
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

<div class="results" role="radiogroup" aria-label={m.deezer_results()}>
  {#each results as found, i (found.id)}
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
      <span class="cover"><Cover src={coverOf(found)} seed={found.title} /></span>
      <span class="text">
        <span class="title">{found.title}</span>
        <span class="artist">{found.artist}</span>
        <span class="meta">{metaOf(found)}</span>
      </span>
      <span class="match">
        <span class={['pill', tone(found.score)]}>{m.deezer_match({ score: found.score })}</span>
        <span class="why">
          {m.deezer_same_durations({ same: found.same_durations, count: files })}
        </span>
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
    flex: 0 0 64px;
    --radius-xl: 8px;
    --shadow-card: none;
  }

  .text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .title {
    overflow: hidden;
    font-size: var(--font-size-base);
    font-weight: 700;
    white-space: nowrap;
    text-overflow: ellipsis;
  }

  .artist {
    color: var(--text-2);
    font-size: var(--font-size-md);
  }

  .meta,
  .why {
    color: var(--text-muted);
    font-size: var(--font-size-sm);
  }

  .why {
    font-size: var(--font-size-xs);
  }

  .match {
    flex: none;
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: var(--space-1);
  }

  .pill {
    padding: 3px 10px;
    border-radius: var(--radius-full);
    font-size: var(--font-size-sm);
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }

  .high {
    background: var(--accent);
    color: var(--on-accent);
  }

  .mid {
    background: #f2c14e;
    color: #0b0b0f;
  }

  .low {
    background: var(--white-12);
    color: var(--text-2);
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
    .result {
      flex-wrap: wrap;
    }

    .match {
      align-items: flex-start;
    }
  }
</style>
