<script lang="ts">
  import { resolve } from '$app/paths';
  import Icon from '../components/Icon.svelte';
  import { formatBytes, formatClock, formatDate } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import type { LibraryRoot } from '../settings/tabs';
  import { folderHref, typeOf, type Entry, type BookEntry } from './folders';

  /**
   * The entries of a folder: a subfolder opens, an audio file shows its tags in
   * "Metadati" (`onselect`), "Senza tag" marks a file without a title tag or a folder with one.
   */
  type Row = Entry | (BookEntry & { root?: LibraryRoot });
  let {
    root = 'music',
    entries,
    names,
    selected,
    onselect
  }: {
    root?: LibraryRoot;
    entries: Row[];
    /** The folder the entries are in. */
    names: string[];
    /** The name of the audio file whose tags show. */
    selected?: string;
    onselect?: (name: string) => void;
  } = $props();

  const href = (entry: Row) =>
    'root' in entry && entry.root
      ? folderHref(entry.root)
      : folderHref(root, [...names, entry.name]);
  const icon = (entry: Row) =>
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
    {#each entries as entry ('root' in entry ? entry.root : entry.name)}
      <tr class={[entry.name === selected && 'selected']}>
        <td>
          <span class="name">
            <span class={['icon', entry.kind]}><Icon name={icon(entry)} size={18} /></span>
            <span class="label">
              {#if entry.kind === 'folder'}
                <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- folderHref resolves the section -->
                <a href={href(entry)} data-sveltekit-reset="false">{entry.name}</a>
              {:else if 'book_id' in entry && entry.book_id}
                <a
                  href={resolve('/(app)/audiobooks/[id]', { id: String(entry.book_id) })}
                  title={entry.title ?? undefined}
                >
                  {entry.name}
                </a>
              {:else if entry.kind === 'audio' && onselect}
                <button
                  type="button"
                  aria-pressed={entry.name === selected}
                  aria-label={m.folders_show_tags({ name: entry.name })}
                  onclick={() => onselect?.(entry.name)}
                >
                  {entry.name}
                </button>
              {:else}
                <span class="other">{entry.name}</span>
              {/if}
              {#if 'untagged' in entry && entry.untagged}<span class="untagged">
                  {m.folders_untagged()}
                </span>{/if}
            </span>
          </span>
        </td>
        <td class="type wide">{typeOf(entry)}</td>
        <td class="end num subtle wide">
          {entry.duration_ms ? formatClock(entry.duration_ms / 1000) : '—'}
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
    table-layout: fixed;
    border-collapse: collapse;
    font-size: var(--font-size-md);
  }

  tr {
    display: grid;
    grid-template-columns: minmax(0, 1.6fr) 150px 72px 96px 120px;
    align-items: center;
  }
  th,
  td {
    min-width: 0;
    display: flex;
    align-items: center;
    overflow-wrap: anywhere;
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
    min-height: 52px;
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
    justify-content: flex-end;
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
    flex: 0 0 18px;
    place-items: center;
    color: var(--text-subtle);
  }

  .icon.folder {
    color: #f2c14e;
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
    overflow-wrap: anywhere;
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
    font-family: inherit;
    line-height: inherit;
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

  @container (max-width:620px) {
    tr {
      grid-template-columns: minmax(0, 1.6fr) 100px 64px 80px 98px;
    }
    th,
    td {
      padding-inline: 4px;
    }
  }

  /* On a phone the name takes the room of "Tipo", "Durata" and "Modificato". */
  @container (max-width:510px) {
    tr {
      grid-template-columns: minmax(0, 1fr) 90px;
    }
    th,
    td {
      padding-inline: 4px;
    }
    .name {
      gap: 6px;
    }
    .untagged {
      max-width: 100%;
    }

    .wide {
      display: none;
    }
  }
</style>
