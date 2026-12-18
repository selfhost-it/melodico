<script lang="ts">
  import Icon from '../components/Icon.svelte';
  import ProgressBar from '../components/ProgressBar.svelte';
  import { m } from '../paraglide/messages';
  import { clock } from './format';
  import { stateOf } from './listen.svelte';
  import { appBook } from './player.svelte';
  import type { AudiobookDetail } from './types';
  let { detail, compact = false }: { detail: AudiobookDetail; compact?: boolean } = $props();
  let all = $state(false);
  const playback = $derived(stateOf(detail.book));
  const start = $derived(compact && !all ? Math.max(0, playback.idx - 2) : 0);
</script>

{#if start}
  <button type="button" class="earlier" onclick={() => (all = true)}>
    {m.book_earlier({ count: start })}
  </button>
{/if}
<ol class:compact aria-label={compact ? m.book_next() : m.book_chapters()}>
  {#each detail.chapters.slice(start) as ch (ch.idx)}
    {@const done = playback.status === 'finished' || ch.idx < playback.idx}
    {@const current =
      !done && ch.idx === playback.idx && (compact || playback.status === 'in_progress')}
    {@const length = ch.end_ms - ch.start_ms}
    <li>
      <button
        type="button"
        class:current
        class:done
        aria-current={current ? 'true' : undefined}
        onclick={() => appBook().play(detail, ch.start_ms)}
      >
        <span class="dot">
          {#if done}<Icon name="check" size={14} />{:else}{ch.idx + 1}{/if}
        </span>
        <span class="name">
          {ch.title}
          {#if current && length > 0}<ProgressBar
              label={ch.title}
              value={Math.max(0, Math.min(length, playback.position - ch.start_ms))}
              max={length}
            />{/if}
        </span>
        {#if !compact}<span class="time mono start">{clock(ch.start_ms)}</span>{/if}
        <span class="time mono">{clock(length)}</span>
      </button>
    </li>
  {/each}
</ol>

<style>
  ol {
    list-style: none;
    padding: 0;
    margin: 0;
    container-type: inline-size;
  }
  button {
    width: 100%;
    display: grid;
    grid-template-columns: 36px 1fr 96px 72px;
    gap: 12px;
    align-items: center;
    text-align: left;
    min-height: 56px;
    padding: 8px 12px;
    border: 0;
    border-radius: 12px;
    background: none;
    color: var(--text);
    font: inherit;
    font-weight: 500;
    cursor: pointer;
  }
  button:hover,
  .current {
    background: var(--white-08);
  }
  .current {
    font-weight: 700;
  }
  .time,
  .done,
  .earlier {
    color: var(--text-muted);
  }
  .time {
    text-align: right;
    font-size: 12px;
  }
  .dot {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border: 1px solid var(--white-18);
    border-radius: 50%;
    font-size: 12px;
  }
  .current .dot {
    background: var(--accent);
    color: var(--on-accent);
  }
  .name {
    display: grid;
    gap: 6px;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .earlier {
    display: block;
    min-height: 44px;
    font-size: 13px;
    font-weight: 600;
  }
  .compact button {
    grid-template-columns: 26px 1fr auto;
    min-height: 52px;
    font-size: 13px;
  }
  .compact .dot {
    width: 26px;
    height: 26px;
    border: none;
  }
  .compact .done .dot {
    background: var(--white-08);
  }
  @container (max-width:500px) {
    button {
      grid-template-columns: 32px 1fr auto;
      gap: 8px;
    }
    .start {
      display: none;
    }
  }
</style>
