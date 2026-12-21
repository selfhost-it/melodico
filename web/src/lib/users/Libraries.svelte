<script lang="ts">
  import Switch from '../components/Switch.svelte';
  import { m } from '../paraglide/messages';
  import { libraryKinds, type Libraries } from './rights';
  import type { UserList } from './users';

  /** The libraries a user sees, as switches with what each holds: "Musica · 156 brani". */
  let {
    value,
    counts,
    onchange
  }: {
    value: Libraries;
    counts: UserList['libraries'];
    onchange: (libraries: Libraries) => void;
  } = $props();

  const labels = { music: m.lib_music, audiobooks: m.lib_audiobooks, radio: m.lib_radio };
  const held = $derived({
    music: m.tracks_count({ count: counts.tracks }),
    audiobooks: m.users_books_count({ count: counts.audiobooks }),
    radio: m.users_web_stations()
  });
</script>

<div class="libraries">
  {#each libraryKinds as kind (kind)}
    <Switch
      label={labels[kind]()}
      description={held[kind]}
      bind:checked={() => value[kind], (on) => onchange({ ...value, [kind]: on })}
    />
  {/each}
</div>

<style>
  .libraries :global(.row) {
    min-height: 48px;
  }
  .libraries :global(.text) {
    display: block;
  }
  .libraries :global(label) {
    font-weight: 400;
  }
  .libraries :global(.description)::before {
    content: ' · ';
  }
</style>
