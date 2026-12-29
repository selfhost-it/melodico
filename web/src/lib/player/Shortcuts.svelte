<script lang="ts">
  import { appBook } from '../audiobooks/player.svelte';
  import Dialog from '../components/Dialog.svelte';
  import { m } from '../paraglide/messages';
  import { appPlayer } from './app';
  import { run, shortcutOf } from './shortcuts';

  /**
   * The keyboard shortcuts of the player, outside text fields, and the "Scorciatoie" dialog
   * that `?` opens.
   */
  let open = $state(false);

  function keydown(event: KeyboardEvent) {
    const shortcut = shortcutOf(event);
    if (!shortcut || shortcut === 'lyrics') return;
    if (shortcut === 'help') open = true;
    else if (!run(shortcut, appPlayer())) return;
    event.preventDefault();
  }

  const rows = $derived([
    [m.shortcuts_key_space(), m.shortcuts_toggle()],
    [
      m.shortcuts_key_seek(),
      appBook().detail ? m.book_player_seek_keys(appBook().preferences.skips) : m.shortcuts_seek()
    ],
    [
      m.shortcuts_key_track(),
      appBook().detail ? m.book_player_chapter_keys() : m.shortcuts_track()
    ],
    [m.shortcuts_key_volume(), m.shortcuts_volume()],
    [m.shortcuts_key_mute(), m.shortcuts_mute()],
    [m.lyrics_key(), m.lyrics_shortcut()],
    [m.shortcuts_key_help(), m.shortcuts_help()]
  ]);
</script>

<svelte:window onkeydown={keydown} />

<Dialog
  bind:open
  title={m.shortcuts_title()}
  description={m.shortcuts_description()}
  closeLabel={m.close()}
>
  <dl class="keys">
    {#each rows as [keys, action] (keys)}
      <dt><kbd>{keys}</kbd></dt>
      <dd>{action}</dd>
    {/each}
  </dl>
</Dialog>

<style>
  .keys {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: var(--space-2) var(--space-4);
    align-items: center;
    margin: 0;
  }
  dd {
    margin: 0;
  }
  kbd {
    display: inline-block;
    padding: 3px 8px;
    border-radius: var(--radius-sm);
    background: var(--white-08);
    font-family: var(--font-ui);
    font-size: var(--font-size-xs);
    font-weight: 600;
    white-space: nowrap;
  }
</style>
