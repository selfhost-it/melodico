<script lang="ts">
  import { m } from '../paraglide/messages';
  import { openAuthorMetadata } from '../openlibrary/panel';
  import Button from '../components/Button.svelte';
  import { watchClipping } from '../components/clipped';
  import type { components } from '../api/schema';
  import { authorMetadataQuery } from './api';

  let {
    author,
    metadata
  }: { author: components['schemas']['AudiobookAuthorDetail']; metadata: boolean } = $props();
  const linked = $derived(!!author.linked && !author.bio);
  const record = authorMetadataQuery(
    () => author.id,
    () => linked
  );
  const bio = $derived(author.bio || (linked ? record.data?.bio : undefined));
  let heading: HTMLHeadingElement;
  let text = $state<HTMLParagraphElement>();
  let expandedText = $state<string>();
  const expanded = $derived(!!bio && expandedText === bio);
  let clipped = $state(false);
  $effect(() => {
    if (!text || !bio || expanded) return;
    return watchClipping([text], (value) => (clipped = value));
  });
</script>

<section aria-labelledby="bio-title">
  <h2 id="bio-title" tabindex="-1" bind:this={heading}>{m.author_bio()}</h2>
  {#if linked && record.isPending}
    <p aria-busy="true">{m.state_loading()}</p>
  {:else if linked && record.isError}
    <p role="alert">{m.error_generic()}</p>
    <Button onclick={() => record.refetch()}>{m.state_retry()}</Button>
  {:else if bio}
    <p id="author-bio" tabindex="-1" bind:this={text} class:closed={!expanded}>{bio}</p>
    {#if !expanded && clipped}
      <button
        type="button"
        aria-controls="author-bio"
        aria-expanded="false"
        onclick={() => {
          expandedText = bio;
          text?.focus();
        }}
      >
        {m.author_bio_more()}
      </button>
    {/if}
  {:else}
    <div class="missing">
      <p>
        {author.linked
          ? m.openlibrary_author_no_bio()
          : m.author_bio_missing({ name: author.name })}<span>{m.author_bio_source()}</span>
      </p>
      {#if metadata}
        <Button
          class="metadata"
          icon="search"
          onclick={() => openAuthorMetadata(author.id, author.tag_name, heading)}
        >
          {m.book_metadata()}
        </Button>
      {/if}
    </div>
  {/if}
</section>

<style>
  p {
    margin: 0;
    overflow-wrap: anywhere;
  }
  #author-bio {
    white-space: pre-line;
    line-height: 1.55;
    color: var(--text-2);
    margin-top: 12px;
  }
  .closed {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 4;
    line-clamp: 4;
    overflow: hidden;
  }
  .missing :global(.metadata) {
    height: 40px;
    min-height: 40px;
    border-color: var(--white-18);
    font-size: 13px;
    font-weight: 600;
  }
  button {
    min-height: 44px;
    background: none;
    border: 0;
    padding: 0;
    cursor: pointer;
    color: var(--accent);
    font: inherit;
    font-weight: 600;
  }
  .missing {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 16px;
    margin-top: 12px;
    padding: 16px 18px;
    border: 1px dashed rgba(255, 255, 255, 0.16);
    border-radius: 16px;
    color: var(--text-muted);
  }
  .missing p {
    flex: 1 1 360px;
    min-width: 0;
  }
  span {
    display: block;
    margin-top: 2px;
    color: var(--text-subtle);
    font-size: 12px;
  }
</style>
