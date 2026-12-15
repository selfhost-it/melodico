<script lang="ts">
  import { resolve } from '$app/paths';
  import Icon from '../components/Icon.svelte';
  import { formatBytes, formatClock, formatDate } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import { routePath, typeOf, type Entry } from './folders';

  /**
   * The entries of a folder: a subfolder opens, an audio file shows its tags in
   * "Metadati" (`onselect`), "Senza tag" marks a file without a title tag or a folder with one.
   */
  let {
    entries,
    names,
    selected,
    onselect
  }: {
    entries: Entry[];
    /** The folder the entries are in. */
    names: string[];
    /** The name of the audio file whose tags show. */
    selected?: string;
    onselect: (name: string) => void;
  } = $props();

  const href = (name: string) =>
    resolve('/(app)/folders/[...path]', { path: routePath([...names, name]) });
  const icon = (entry: Entry) =>
    entry.kind === 'folder' ? 'folder' : entry.kind === 'audio' ? 'track' : 'file';
</script>

<table aria-label={m.folders_table()}>
  <thead>
    <tr>
      <th scope="col">{m.folders_col_name()}</th>
      <th scope="col" class="wide">{m.folders_col_type()}</th>
      <th scope="col" class="end wide">{m.folders_col_duration()}</th>
      <th scope="col" class="end">{m.folders_col_size()}</th>
      <th scope="col" class="end wide">{m.folders_col_modified()}</th>
    </tr>
  </thead>
  <tbody>
    {#each entries as entry (entry.name)}
      <tr class={[entry.name === selected && 'selected']}>
        <td>
          <span class="name">
            <span class={['icon', entry.kind]}><Icon name={icon(entry)} size={18} /></span>
            <span class="label">
              {#if entry.kind === 'folder'}
                <a href={href(entry.name)}>{entry.name}</a>
              {:else if entry.kind === 'audio'}
                <button
                  type="button"
                  aria-pressed={entry.name === selected}
                  aria-label={m.folders_show_tags({ name: entry.name })}
                  onclick={() => onselect(entry.name)}
                >
                  {entry.name}
                </button>
              {:else}
                <span class="other">{entry.name}</span>
              {/if}
              {#if entry.untagged}<span class="untagged">{m.folders_untagged()}</span>{/if}
            </span>
          </span>
        </td>
        <td class="type wide">{typeOf(entry)}</td>
        <td class="end num subtle wide">
          {entry.tracks ? formatClock(entry.duration_ms / 1000) : '—'}
        </td>
        <td class="end num">
          {entry.kind === 'folder' && !entry.size ? '—' : formatBytes(entry.size)}
        </td>
        <td class="end num subtle wide">
          {entry.modified != null ? formatDate(new Date(entry.modified * 1000)) : '—'}
        </td>
      </tr>
    {/each}
  </tbody>
</table>

<style>
  table {
    width: 100%;
    border-collapse: collapse;
    font-size: var(--font-size-md);
  }

  th {
    height: 36px;
    padding: 0 10px;
    border-bottom: 1px solid var(--white-08);
    color: var(--text-subtle);
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: 0.1em;
    text-align: left;
    text-transform: uppercase;
  }

  td {
    height: 52px;
    padding: var(--space-1) 10px;
    color: var(--text-3);
  }

  tr.selected td {
    background: var(--white-06);
  }

  tr.selected td:first-child {
    border-radius: var(--radius-lg) 0 0 var(--radius-lg);
  }

  tr.selected td:last-child {
    border-radius: 0 var(--radius-lg) var(--radius-lg) 0;
  }

  .end {
    text-align: right;
    white-space: nowrap;
  }

  .type,
  .subtle {
    color: var(--text-muted);
  }

  .name {
    display: flex;
    align-items: center;
    gap: var(--space-3);
    min-width: 0;
  }

  .icon {
    display: grid;
    flex: 0 0 28px;
    place-items: center;
    color: var(--text-subtle);
  }

  .icon.folder {
    color: var(--accent);
  }

  /* The name, then the badge below it when the line is full. */
  .label {
    display: flex;
    flex: 1;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-1) var(--space-2);
    min-width: 0;
  }

  /* A name breaks between words; only a word longer than the line breaks inside. */
  a,
  button,
  .other {
    min-width: 0;
    overflow-wrap: break-word;
    color: var(--text-2);
    font-size: var(--font-size-base);
    font-weight: 500;
  }

  a {
    color: var(--text);
    font-weight: 600;
    text-decoration: none;
  }

  a:hover {
    text-decoration: underline;
  }

  button {
    padding: 0;
    border: 0;
    background: transparent;
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  button[aria-pressed='true'] {
    color: var(--accent);
    font-weight: 600;
  }

  .untagged {
    flex: none;
    padding: 2px var(--space-2);
    border-radius: var(--radius-full);
    background: color-mix(in srgb, #f2c14e 14%, transparent);
    color: #f2c14e;
    font-size: var(--font-size-xs);
    font-weight: 700;
  }

  /* On a phone the name takes the room of "Tipo", "Durata" and "Modificato". */
  @media (max-width: 600px) {
    .wide {
      display: none;
    }
  }
</style>
