<script lang="ts">
  import { onMount } from 'svelte';
  import { SvelteMap } from 'svelte/reactivity';
  import { api, ApiError } from '../api';
  import { cover } from '../audiobooks/format';
  import type { AudiobookDetail } from '../audiobooks/types';
  import Button from '../components/Button.svelte';
  import Cover from '../components/Cover.svelte';
  import Select from '../components/Select.svelte';
  import ServiceOffline from '../components/ServiceOffline.svelte';
  import Switch from '../components/Switch.svelte';
  import { m } from '../paraglide/messages';
  import ComparisonTable from './ComparisonTable.svelte';
  import Loading from './Loading.svelte';
  import {
    coverUrl,
    editionLabel,
    type Work,
    type Edition,
    type Mode,
    type Preview,
    type ImportRequest
  } from './openlibrary';

  let {
    detail,
    found,
    request = $bindable(),
    onerror
  }: {
    detail: AudiobookDetail;
    found: Work;
    request?: ImportRequest;
    onerror: (error: unknown) => void;
  } = $props();

  const book = $derived(detail.book);
  const id = $props.id();
  const modes = [
    ['replace', m.openlibrary_mode_replace, m.openlibrary_mode_replace_hint],
    ['fill', m.openlibrary_mode_fill, m.openlibrary_mode_fill_hint]
  ] as const;
  let mode = $state<Mode>('replace');
  let edition = $state('any');
  const editions = new SvelteMap<string, Edition>();
  let useCover = $state(false);
  let preferCover = $state(false);
  let preview = $state<Preview>();
  let busy = $state(true);
  let offline = $state(false);
  let heading = $state<HTMLHeadingElement>();
  let offset = $state(0);
  let calls = 0;
  const options = $derived.by(() => {
    const items = [...editions.values()].map((e) => ({ label: editionLabel(e), value: e.id }));
    // An ISBN may identify an edition outside the loaded pages.
    if (found.edition_id && !items.some((i) => i.value === found.edition_id)) {
      items.unshift({ value: found.edition_id, label: found.title + ' · ' + found.edition_id });
    }
    return [{ value: 'any', label: m.openlibrary_edition_any() }, ...items];
  });

  function choice() {
    return { work_id: found.id, edition_id: edition === 'any' ? null : edition, mode };
  }

  async function load(next = offset) {
    const call = ++calls;
    busy = true;
    offline = false;
    request = undefined;
    offset = next;
    try {
      const { data } = await api.POST('/api/audiobooks/{id}/openlibrary/preview', {
        params: { path: { id: book.id } },
        body: { ...choice(), editions_offset: offset }
      });
      if (call !== calls || !data) return;
      for (const entry of data.editions.items) editions.set(entry.id, entry);
      preview = data;
      useCover = !!data.cover_id && preferCover;
    } catch (error) {
      if (call !== calls) return;
      preview = undefined;
      offline = error instanceof ApiError && error.status === 502;
      if (!offline) onerror(error);
    } finally {
      if (call === calls) busy = false;
    }
  }
  $effect(() => {
    if (preview && !busy) request = { ...choice(), use_cover: useCover };
  });

  onMount(() => {
    heading?.focus();
    edition = found.edition_id ?? 'any';
    preferCover = detail.import?.use_cover ?? !book.cover_hash;
    void load();
    return () => {
      calls++;
    };
  });
</script>

<div class="review">
  <div>
    <h3 tabindex="-1" bind:this={heading}>{preview?.work.title ?? found.title}</h3>
    <p>
      {[
        found.authors.map((a) => a.name).join(', ') ||
          preview?.fields.find((row) => row.field === 'authors')?.provider,
        preview?.work.first_publish_year ?? found.first_publish_year
      ]
        .filter(Boolean)
        .join(' · ')}
    </p>
  </div>
  {#if preview}
    <div class="covers">
      <figure>
        <div class="art"><Cover ratio="128 / 180" src={cover(book, 256)} seed={book.title} /></div>
        <figcaption>
          {#if detail.import?.cover_imported}
            {m.openlibrary_cover_imported()}
          {:else}
            {book.cover_hash ? m.openlibrary_cover_files() : m.openlibrary_cover_none()}
          {/if}
        </figcaption>
      </figure>
      <figure>
        <div class="art">
          <Cover
            ratio="128 / 180"
            src={preview.cover_id ? coverUrl(preview.cover_id, 256) : undefined}
            seed={found.title}
          />
        </div>
        <figcaption>
          {preview.cover_id ? m.openlibrary_cover_provider() : m.openlibrary_cover_provider_none()}
        </figcaption>
      </figure>
    </div>
    <Switch
      label={m.openlibrary_cover_use()}
      description={detail.import?.cover_imported
        ? preview.cover_id
          ? m.openlibrary_cover_restore()
          : m.openlibrary_cover_keep()
        : undefined}
      disabled={busy || !preview.cover_id}
      bind:checked={
        () => useCover,
        (value) => {
          preferCover = useCover = value;
        }
      }
    />
    <div class="editions">
      <Select
        label={m.openlibrary_edition()}
        items={options}
        value={edition}
        onchange={(value) => {
          edition = value;
          void load();
        }}
      />
      {#if preview.editions.offset + 50 < preview.editions.total && preview.editions.offset < 10000}
        <Button aria-disabled={busy} onclick={() => !busy && load(preview!.editions.offset + 50)}>
          {m.openlibrary_more_editions()}
        </Button>
      {/if}
    </div>
    <div class="modes" role="radiogroup" aria-label={m.openlibrary_modes()}>
      {#each modes as [key, title, hint] (key)}
        <label class:selected={mode === key}>
          <input
            type="radio"
            name={id}
            value={key}
            checked={mode === key}
            onchange={() => {
              mode = key;
              void load();
            }}
          />
          <span><strong>{title()}</strong>{hint()}</span>
        </label>
      {/each}
    </div>
  {/if}
  {#if busy}
    <Loading label={m.openlibrary_comparing()} />
  {:else if offline}
    <ServiceOffline
      title={m.openlibrary_offline()}
      hint={m.openlibrary_offline_hint()}
      onretry={() => load()}
    />
  {:else if preview}
    <ComparisonTable fields={preview.fields} />
  {/if}
</div>

<style>
  .review {
    display: flex;
    flex-direction: column;
    gap: 12px;
    overflow-wrap: anywhere;
    color: var(--text-2);
    font-size: var(--font-size-md);
  }
  h3,
  p,
  figure {
    margin: 0;
  }
  h3 {
    width: fit-content;
    border-radius: 4px;
    margin-bottom: 6px;
    font-size: var(--font-size-lg);
    color: var(--text);
  }
  .covers,
  .modes {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 12px;
  }
  figure {
    display: grid;
    justify-items: center;
    gap: 10px;
  }
  .art {
    width: 128px;
    --radius-xl: 10px;
  }
  .editions {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
  }
  .editions :global(.btn) {
    white-space: normal;
    max-width: 100%;
    padding-block: 8px;
  }
  .editions :global(.select span) {
    text-align: left;
    overflow-wrap: anywhere;
  }
  .editions :global(.select .select-label),
  .editions :global(.select svg) {
    flex: none;
  }
  label {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    border: 1px solid var(--white-12);
    border-radius: 14px;
    padding: 14px;
    cursor: pointer;
  }
  label.selected {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 10%, var(--surface-raised));
  }
  input {
    accent-color: var(--accent);
    width: 18px;
    height: 18px;
    flex: none;
    margin: 0;
  }
  strong {
    display: block;
    color: var(--text);
    margin-bottom: 4px;
  }
  @media (max-width: 760px) {
    .covers,
    .modes {
      grid-template-columns: 1fr;
    }
  }
</style>
