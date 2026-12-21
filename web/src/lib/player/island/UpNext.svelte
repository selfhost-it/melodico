<script lang="ts">
  import { tick } from 'svelte';
  import { placeholder } from '../../components/cover';
  import Icon from '../../components/Icon.svelte';
  import { m } from '../../paraglide/messages';
  import { artistsOf, coverOf } from '../now';
  import type { Player } from '../player.svelte';

  /** How many tracks "Prossimi" shows. */
  const SHOWN = 5;

  /**
   * "Prossimi" of the full player: the next playable tracks of the queue. A row plays its
   * track; its buttons move it up or down and remove it from the queue.
   */
  let { player }: { player: Player } = $props();

  const queue = $derived(player.queue);
  // The playable entries after the current one: a move swaps a row with its visible neighbour, past
  // the disabled tracks hidden between them.
  const playable = $derived(
    queue.entries
      .map((entry, i) => ({ ...entry, i }))
      .slice(queue.index + 1)
      .filter((e) => !e.track.disabled)
  );
  const next = $derived(playable.slice(0, SHOWN));

  let list: HTMLElement | undefined = $state();

  /** Removes the entry `i`, shown at `row`: the focus goes to the remove button that takes its place. */
  async function remove(i: number, row: number) {
    player.remove(i);
    await tick();
    const buttons = list?.querySelectorAll<HTMLButtonElement>('.remove') ?? [];
    (buttons[row] ?? buttons[row - 1] ?? list)?.focus();
  }

  const sub = (track: (typeof next)[number]['track']) =>
    [artistsOf(track), track.album].filter(Boolean).join(' · ');
</script>

<div class="up-next" bind:this={list} tabindex="-1">
  <h2>{m.player_up_next()}</h2>
  {#if next.length}
    <ul>
      {#each next as entry, row (entry.key)}
        {@const title = entry.track.title}
        <li>
          <button type="button" class="pick" onclick={() => player.jump(entry.i)}>
            <span class="thumb" style:background={placeholder(entry.track.album ?? title)}>
              {#if coverOf(entry.track, 64)}<img src={coverOf(entry.track, 64)} alt="" />{/if}
            </span>
            <span class="text">
              <span class="name">{title}</span>
              <span class="sub">{sub(entry.track)}</span>
            </span>
          </button>
          <button
            type="button"
            class="btn btn-icon"
            aria-label={m.player_move_up({ title })}
            disabled={row === 0}
            onclick={() => player.move(entry.i, playable[row - 1].i)}
          >
            <Icon name="chevron-up" size={16} />
          </button>
          <button
            type="button"
            class="btn btn-icon"
            aria-label={m.player_move_down({ title })}
            disabled={!playable[row + 1]}
            onclick={() => player.move(entry.i, playable[row + 1].i)}
          >
            <Icon name="chevron-down" size={16} />
          </button>
          <button
            type="button"
            class="btn btn-icon remove"
            aria-label={m.player_remove({ title })}
            onclick={() => remove(entry.i, row)}
          >
            <Icon name="close" size={16} />
          </button>
        </li>
      {/each}
    </ul>
  {:else}
    <p>{m.player_up_next_empty()}</p>
  {/if}
</div>

<style>
  .up-next {
    padding-top: 12px;
    border-top: 1px solid var(--white-08);
    outline: none;
  }

  h2 {
    margin: 0 0 4px;
    color: var(--text-3);
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: 0.14em;
    text-transform: uppercase;
  }

  ul {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
  }

  li .btn-icon {
    flex: none;
    width: 36px;
    min-height: 36px;
  }

  .pick {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 12px;
    min-width: 0;
    min-height: 60px;
    padding: 4px 6px;
    border: 0;
    border-radius: 10px;
    background: transparent;
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .pick:hover {
    background: var(--white-06);
  }

  .thumb {
    flex: 0 0 40px;
    height: 40px;
    border-radius: 6px;
    overflow: hidden;
  }

  .thumb img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .text {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .name,
  .sub {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .name {
    font-weight: 600;
  }

  .sub,
  p {
    color: var(--text-3);
    font-size: var(--font-size-sm);
  }

  p {
    margin: 0;
  }
</style>
