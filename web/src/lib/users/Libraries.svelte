<script lang="ts">
  import Icon from '../components/Icon.svelte';
  import { m } from '../paraglide/messages';
  import { libraryKinds, type Libraries } from './rights';
  import type { UserList } from './users';

  /** The libraries a user sees, as checkboxes with what each holds: "Musica · 156 brani". */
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
    <label class="library" class:on={value[kind]}>
      <input
        class="visually-hidden"
        type="checkbox"
        checked={value[kind]}
        onchange={(event) => onchange({ ...value, [kind]: event.currentTarget.checked })}
      />
      <span class="box" aria-hidden="true">
        {#if value[kind]}<Icon name="check" size={13} />{/if}
      </span>
      {labels[kind]()}
      <span class="count">{held[kind]}</span>
    </label>
  {/each}
</div>

<style>
  .libraries {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }

  .library {
    display: inline-flex;
    align-items: center;
    gap: 10px;
    min-height: 48px;
    padding: 0 16px 0 12px;
    border: 1px solid var(--white-12);
    border-radius: var(--radius-2xl);
    font-weight: 600;
    cursor: pointer;
  }

  .library.on {
    border-color: var(--white-24);
    background: var(--white-05);
  }

  .library:has(input:focus-visible) {
    outline: 2px solid var(--focus);
    outline-offset: 2px;
  }

  .box {
    display: grid;
    place-items: center;
    box-sizing: border-box;
    width: 20px;
    height: 20px;
    border: 1.5px solid var(--white-40);
    border-radius: var(--radius-sm);
    color: var(--on-accent);
  }

  .on .box {
    border-color: var(--accent);
    background: var(--accent);
  }

  .count {
    color: var(--text-subtle);
    font-size: var(--font-size-sm);
    font-weight: 500;
  }
</style>
