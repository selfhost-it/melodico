<script lang="ts">
  import { duration } from '../audiobooks/format';
  import DetailBar from '../shell/DetailBar.svelte';
  import Button from '../components/Button.svelte';
  import { m } from '../paraglide/messages';
  import { heroColors, heroMeta } from './author';
  import type { Author } from './authors';
  import AuthorMenu from './AuthorMenu.svelte';
  import AuthorPortrait from './AuthorPortrait.svelte';
  import { playback } from './playback';

  let { author, editable, metadata }: { author: Author; editable: boolean; metadata: boolean } =
    $props();
  const colors = $derived(heroColors(author.books));
  const meta = $derived(heroMeta(author.books));
  const play = $derived(playback(author));
  let header = $state<HTMLElement>();
  const subtitle = $derived(
    [m.authors_books_count({ count: meta.books }), author.genres[0]].filter(Boolean).join(' · ')
  );
</script>

{#snippet actions(compact: boolean)}
  <Button
    variant="primary"
    size={compact ? 'md' : 'lg'}
    data-detail-action="play"
    class={compact ? 'compact-play' : undefined}
    icon={play.playing ? 'pause' : 'play'}
    onclick={play.onplay}
  >
    <span>{play.playLabel}</span>
  </Button>
  {#if editable}
    <AuthorMenu {author} {metadata} {compact} />
  {/if}
{/snippet}

<DetailBar watch={header} title={author.name} {subtitle}>
  {#snippet image()}
    <div class="small"><AuthorPortrait {author} size={64} /></div>
  {/snippet}
  {@render actions(true)}
</DetailBar>

<section aria-label={m.page_author()} bind:this={header}>
  <div class="colors" aria-hidden="true" style:background={colors.bg}>
    <span style:background={colors.c1}></span><span style:background={colors.c2}></span>
  </div>
  <div class="portrait"><AuthorPortrait {author} size={512} /></div>
  <div class="info">
    <p class="eyebrow">
      {author.genres.length
        ? m.author_eyebrow({ genres: author.genres.join(' · ') })
        : m.page_author()}
    </p>
    <h1 class="page-title" tabindex="-1">{author.name}</h1>
    <p>
      {[
        m.authors_books_count({ count: meta.books }),
        meta.series && m.authors_series_count({ count: meta.series }),
        duration(meta.durationMs)
      ]
        .filter(Boolean)
        .join(' · ')}
    </p>
    <div class="actions">
      {@render actions(false)}
    </div>
  </div>
</section>

<style>
  section {
    position: relative;
    isolation: isolate;
    overflow: hidden;
    display: flex;
    align-items: flex-end;
    gap: 36px;
    padding: 36px;
    border-radius: var(--radius-island);
    background: var(--surface-raised);
  }
  .colors {
    position: absolute;
    /* Blur at quarter size to keep the effective 90px glow inexpensive on large headers. */
    top: -35%;
    left: -35%;
    width: 42.5%;
    height: 42.5%;
    transform-origin: top left;
    transform: scale(4);
    z-index: -2;
    filter: blur(22.5px) saturate(1.3);
    opacity: 0.7;
  }
  .colors span {
    position: absolute;
    border-radius: 50%;
    left: 50%;
    top: 0;
    width: 60%;
    height: 60%;
  }
  .colors span + span {
    left: 0;
    top: 40%;
    width: 50%;
    height: 50%;
  }
  section::before {
    content: '';
    position: absolute;
    inset: 0;
    z-index: -1;
    background: rgba(11, 11, 15, 0.5);
  }
  .portrait {
    position: relative;
    flex: none;
    width: 240px;
    aspect-ratio: 1;
    border-radius: 50%;
    box-shadow: 0 20px 50px rgba(0, 0, 0, 0.5);
  }
  .info {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 14px;
    overflow-wrap: anywhere;
  }
  p {
    margin: 0;
    color: var(--text-2);
    font-size: var(--font-size-xl);
  }
  .eyebrow {
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.14em;
    text-transform: uppercase;
  }
  h1 {
    margin: 0;
    font-size: var(--font-size-hero);
    line-height: 0.92;
    letter-spacing: -0.04em;
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-top: 6px;
  }
  .actions :global(.btn-primary) {
    min-width: 0;
    padding-left: 20px;
    gap: 10px;
  }
  .small {
    position: relative;
    width: 36px;
    height: 36px;
    border-radius: 50%;
  }
  :global(.detail-bar .compact-play) {
    position: relative;
    flex: none;
    min-height: 40px;
    max-width: 46%;
    padding: 0 16px;
  }
  :global(.detail-bar .compact-play)::after {
    content: '';
    position: absolute;
    inset: -2px 0;
  }
  .actions span,
  :global(.compact-play) span {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  @media (max-width: 800px) {
    section {
      flex-direction: column;
      align-items: flex-start;
      padding: 20px;
      gap: 20px;
    }
    .portrait {
      width: 160px;
    }
    h1 {
      font-size: var(--font-size-h1);
    }
    .info {
      width: 100%;
    }
  }
</style>
