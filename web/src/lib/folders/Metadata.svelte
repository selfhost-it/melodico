<script lang="ts">
  import type { Snippet } from 'svelte';
  import { m } from '../paraglide/messages';
  import { tagFields, type Entry } from './folders';

  /**
   * "Metadati": the tags the scan read from the selected audio file, a tag the file
   * lacks as a dash. `action` ends the head: "Cerca metadati".
   */
  let { entry, action }: { entry?: Entry; action?: Snippet } = $props();

  const warn = $derived(!!entry && (!entry.tags || entry.untagged));
  const label = $derived(
    !entry
      ? ''
      : !entry.tags
        ? m.folders_not_in_library()
        : entry.untagged
          ? m.folders_untagged()
          : m.folders_tags_read()
  );
</script>

<section class={['panel', warn && 'warn']} aria-labelledby="folders-metadata">
  <div class="head">
    <h4 id="folders-metadata">{m.folders_metadata()}</h4>
    {#if entry}
      <span class="pill"><span class="dot" aria-hidden="true"></span>{label}</span>
      <span class="file">{entry.name}</span>
    {/if}
    {#if action}<span class="action">{@render action()}</span>{/if}
  </div>
  {#if !entry}
    <p class="note">{m.folders_pick_file()}</p>
  {:else if !entry.tags}
    <p class="note">{m.folders_not_in_library_note()}</p>
  {:else}
    <dl>
      {#each tagFields(entry.tags) as field (field.label)}
        <div>
          <dt>{field.label}</dt>
          <dd class={[!field.value && 'none']}>{field.value || '—'}</dd>
        </div>
      {/each}
    </dl>
    {#if entry.untagged}<p class="note">{m.folders_untagged_note()}</p>{/if}
  {/if}
</section>

<style>
  .panel {
    --tone: var(--accent);
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    padding: 18px var(--space-5) var(--space-5);
    border: 1px solid var(--white-08);
    border-radius: 18px;
    background: var(--surface-raised);
  }

  .warn {
    --tone: #f2c14e;
    border-color: color-mix(in srgb, var(--tone) 30%, transparent);
    background: color-mix(in srgb, var(--tone) 6%, var(--surface-raised));
  }

  .head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-3);
  }

  h4 {
    margin: 0;
    font-size: var(--font-size-lg);
    font-weight: 600;
  }

  .pill {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 26px;
    padding: 0 10px;
    border-radius: var(--radius-full);
    background: color-mix(in srgb, var(--tone) 14%, transparent);
    color: var(--tone);
    font-size: var(--font-size-sm);
    font-weight: 700;
  }

  .dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: currentColor;
  }

  .action {
    margin-left: auto;
  }

  .file {
    min-width: 0;
    color: var(--text-muted);
    font-size: var(--font-size-md);
    overflow-wrap: anywhere;
  }

  dl {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(150px, 100%), 1fr));
    gap: 14px var(--space-6);
    margin: 0;
  }

  dl div {
    min-width: 0;
  }

  dt {
    color: var(--text-subtle);
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: 0.1em;
    text-transform: uppercase;
  }

  dd {
    margin: var(--space-1) 0 0;
    font-size: var(--font-size-base);
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  dd.none {
    color: var(--text-subtle);
  }

  .note {
    margin: 0;
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }

  .warn .note {
    color: #f2e2b0;
  }
  @container (max-width:420px) {
    .panel {
      padding: 12px;
    }
    .action {
      margin-left: 0;
    }
  }
</style>
