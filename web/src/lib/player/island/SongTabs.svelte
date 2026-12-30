<script lang="ts">
  import { Tabs } from 'bits-ui';
  import { m } from '../../paraglide/messages';
  import type { Player } from '../player.svelte';
  import Lyrics from './Lyrics.svelte';
  import type { LyricImports } from './lyrics-query.svelte';
  import UpNext from './UpNext.svelte';

  let {
    player,
    lyrics,
    id,
    onclose
  }: {
    player: Player;
    lyrics: LyricImports;
    id: number;
    onclose: () => void;
  } = $props();
</script>

<Tabs.Root bind:value={lyrics.view.tab} class="song-tabs">
  <Tabs.List class="switcher" aria-label={m.lyrics_tabs()}>
    <Tabs.Trigger value="queue">
      <span class="stack" aria-hidden="true"><i></i><i></i><i></i></span>
      {m.player_up_next()}
    </Tabs.Trigger>
    <Tabs.Trigger value="lyrics" aria-keyshortcuts="T">
      <span class="lines" aria-hidden="true"><i></i><i></i><i></i></span>
      {m.lyrics_title()}
    </Tabs.Trigger>
  </Tabs.List>
  <Tabs.Content value="queue" tabindex={-1}>
    <UpNext {player} />
  </Tabs.Content>
  <Tabs.Content value="lyrics" class="song-lyrics" tabindex={-1}>
    {#if lyrics.view.tab === 'lyrics'}
      {#key id}
        <Lyrics {id} {player} {lyrics} {onclose} />
      {/key}
    {/if}
  </Tabs.Content>
</Tabs.Root>

<style>
  :global(.song-tabs) {
    display: flex;
    flex-direction: column;
    flex: 1 0 auto;
  }

  :global(.showLyrics .song-tabs) {
    flex: 1;
    min-height: 184px;
  }

  :global(.song-tabs .song-lyrics:not([hidden])) {
    position: relative;
    display: flex;
    flex-direction: column;
    flex: 1 0 132px;
    min-height: 132px;
    overflow: hidden;
  }

  :global(.song-tabs .switcher) {
    display: flex;
    flex: none;
    justify-content: center;
    gap: clamp(4px, 100vw - 324px, 24px);
    height: 52px;
    box-sizing: border-box;
    border-block: 1px solid var(--white-12);
  }

  :global(.song-tabs .switcher button) {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 50px;
    padding: 0 6px;
    background: transparent;
    border: 0;
    color: var(--text-muted);
    font: 700 19px/24px var(--font-display);
    letter-spacing: -0.02em;
    cursor: pointer;
  }

  :global(.song-tabs .switcher button:hover) {
    color: var(--text);
  }

  :global(.song-tabs .switcher button[data-state='active']) {
    color: var(--accent);
  }

  @media (prefers-reduced-motion: no-preference) {
    :global(.song-tabs .switcher button) {
      transition: color 200ms;
    }
  }

  .stack,
  .lines {
    display: flex;
  }

  .stack i {
    position: relative;
    z-index: 3;
    width: 16px;
    height: 16px;
    border-radius: 5px;
    background: currentColor;
    box-shadow: 0 0 0 1.5px #15171d;
  }

  .stack i:first-child::before {
    content: '';
    position: absolute;
    inset: 5px;
    border-radius: 50%;
    background: #15171d;
  }

  .stack i:nth-child(2) {
    z-index: 2;
    margin-left: -12px;
    background: color-mix(in srgb, currentColor 65%, #15171d);
  }

  .stack i:last-child {
    z-index: 1;
    margin-left: -12px;
    background: color-mix(in srgb, currentColor 40%, #15171d);
  }

  .lines {
    flex-direction: column;
    gap: 4px;
  }

  .lines i {
    width: 14px;
    height: 3px;
    border-radius: 2px;
    background: #6b6b75;
  }

  .lines i:nth-child(2) {
    width: 20px;
    background: currentColor;
  }

  .lines i:last-child {
    width: 11px;
  }
</style>
