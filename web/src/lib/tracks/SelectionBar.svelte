<script lang="ts">
  import { can } from '../actions/actions';
  import { disableAll } from '../actions/userdata.svelte';
  import type { components } from '../api/schema';
  import Button from '../components/Button.svelte';
  import AddSelection from '../playlists/AddSelection.svelte';
  import { formatDuration } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import { appPlayer } from '../player/app';
  import { meQuery } from '../shell/session';

  type Track = components['schemas']['Track'];

  /**
   * The bar of the Tracks page while tracks are selected, in place of the filters: how many and how long,
   * and what to do with them all. Each action ends the selection, as in the design. A listener
   * adds to no playlist and disables nothing.
   */
  let { tracks, onclear }: { tracks: readonly Track[]; onclear: () => void } = $props();

  const player = appPlayer();
  const me = meQuery();
  const count = $derived(tracks.length);
  const seconds = $derived(tracks.reduce((sum, t) => sum + t.duration_ms, 0) / 1000);

  function then(action: () => void) {
    action();
    onclear();
  }
</script>

<div class="bar" role="group" aria-label={m.tracks_selection_bar()}>
  <p class="num">
    {m.tracks_count({ count })}<span class="duration">{` · ${formatDuration(seconds)}`}</span>
  </p>
  <Button variant="ghost" icon="play" onclick={() => then(() => player.play([...tracks]))}>
    {m.tracks_play_all()}
  </Button>
  <Button
    variant="ghost"
    icon="queue-add"
    onclick={() => then(() => player.add([...tracks], m.tracks_count({ count })))}
  >
    {m.action_add_to_queue()}
  </Button>
  {#if can(me.data).contribute}
    <AddSelection tracks={[...tracks]} ondone={onclear} />
    <Button
      variant="ghost"
      icon="disable"
      onclick={() => then(() => void disableAll(tracks.map((t) => t.id)))}
    >
      {m.tracks_selection_disable()}
    </Button>
  {/if}
  <Button
    variant="icon"
    icon="close"
    class="clear"
    label={m.tracks_selection_clear()}
    onclick={onclear}
  />
</div>

<style>
  /* The Tracks page: a pill in the accent, with dark text. Half its height as the radius: a pill on one
     line, and on a phone, where the actions wrap, a rounded box that cuts none of them. */
  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-1);
    min-height: 48px;
    padding: var(--space-1) var(--space-2) var(--space-1) var(--space-5);
    border-radius: 24px;
    background: var(--accent);
    color: var(--on-accent);
  }

  .bar :global(.btn) {
    color: var(--on-accent);
  }

  .bar :global(.btn:hover:not(:disabled)) {
    background: rgb(0 0 0 / 10%);
    color: var(--on-accent);
  }

  .bar :global(.btn:focus-visible) {
    outline-color: var(--on-accent);
  }

  .bar :global(.clear) {
    margin-left: auto;
  }

  p {
    margin: 0 var(--space-3) 0 0;
    font-weight: 700;
  }

  .duration {
    font-weight: 500;
  }
</style>
