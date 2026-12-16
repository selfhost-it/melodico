<script lang="ts">
  import type { ApiError } from '../api';
  import type { components } from '../api/schema';
  import { madeUpCover, style, type Shape } from '../auth/covers';
  import Icon from '../components/Icon.svelte';
  import type { IconName } from '../components/icons';
  import { m } from '../paraglide/messages';
  import Browse from './Browse.svelte';

  type Folder = components['schemas']['ServerFolder'];

  /**
   * Step 2 of the setup: the folders of the configuration and whether the server can
   * read them. Read only: they change in the configuration, and the server reads it at start.
   */
  let {
    code,
    music,
    audiobooks,
    onrefused
  }: {
    code: string;
    music?: Folder | null;
    audiobooks?: Folder | null;
    /** As in `Browse`. */
    onrefused: (failure: ApiError) => void;
  } = $props();

  // The fan of covers over the music, the row of books over the audiobooks, as in the design.
  const fan = [0, 1, 2, 3, 4].map((i) => ({
    ...madeUpCover([0, 3, 9, 7, 12][i], [0, 2, 4, 1, 3][i]),
    transform: `rotate(${[-14, -7, 0, 7, 14][i]}deg) translateY(${[26, 10, 0, 10, 26][i]}px)`
  }));
  const bookShapes: Shape[] = [
    ['52%', '-14%', '62%', '62%', '50%', '0deg'],
    ['-20%', '-18%', '70%', '70%', '50%', '0deg'],
    ['18%', '16%', '64%', '90%', '999px 999px 0 0', '0deg'],
    ['-10%', '30%', '120%', '16%', '0', '-8deg'],
    ['30%', '6%', '58%', '58%', '0 0 100% 0', '0deg']
  ];
  const books = [
    ['#123B4A', '#E9A23B', 0],
    ['#E8DCC8', '#D2553B', 2],
    ['#E9E4DA', '#3C6E91', 4],
    ['#1C2340', '#F5D76E', 1],
    ['#B8322A', '#1D1D1D', 3]
  ].map(([bg, color, shape], i) => ({
    bg: bg as string,
    shape: style(bookShapes[shape as number], color as string),
    transform: `translateY(${[18, 6, 0, 6, 18][i]}px)`
  }));

  const states: Record<Folder['state'], () => string> = {
    readable: m.setup_folder_found,
    empty: m.setup_folder_empty,
    not_found: m.setup_folder_not_found,
    unreadable: m.setup_folder_unreadable
  };
</script>

{#snippet card(
  kind: 'music' | 'audiobooks',
  folder: Folder | null | undefined,
  icon: IconName,
  title: string,
  sub: string,
  none: string
)}
  <section aria-labelledby="folder-{kind}">
    <div class="hero {kind}" aria-hidden="true">
      {#if kind === 'music'}
        {#each fan as cover, i (i)}
          <span class="cover" style:background={cover.bg} style:transform={cover.transform}>
            <span style={cover.first}></span><span style={cover.second}></span>
          </span>
        {/each}
      {:else}
        {#each books as book, i (i)}
          <span class="book" style:background={book.bg} style:transform={book.transform}>
            <span style={book.shape}></span>
          </span>
        {/each}
      {/if}
    </div>
    <div class="body">
      <div class="name">
        <span class="icon"><Icon name={icon} size={22} /></span>
        <div>
          <h2 id="folder-{kind}">{title}</h2>
          <p>{sub}</p>
        </div>
      </div>
      {#if folder}
        <div class="folder">
          <p class="label">{m.setup_folder_path()}</p>
          <div class="path">
            <code class:bad={folder.state !== 'readable'}>{folder.path}</code>
            {#if folder.state === 'readable'}
              <Browse {code} root={kind} folder={folder.path} {onrefused} />
            {/if}
          </div>
          <p class="state" class:bad={folder.state !== 'readable'}>
            <Icon name={folder.state === 'readable' ? 'check' : 'alert'} size={16} />
            {states[folder.state]()}
          </p>
        </div>
      {:else}
        <p class="none">{none}</p>
      {/if}
    </div>
  </section>
{/snippet}

<div class="folders">
  <div class="head">
    <h1 class="page-title" tabindex="-1">{m.setup_folders_title()}</h1>
    <p>{m.setup_folders_intro()}</p>
  </div>
  <div class="cards">
    {@render card(
      'music',
      music,
      'track',
      m.setup_music(),
      m.setup_music_sub(),
      m.setup_no_music()
    )}
    {@render card(
      'audiobooks',
      audiobooks,
      'audiobook',
      m.setup_audiobooks(),
      m.setup_audiobooks_sub(),
      m.setup_no_audiobooks()
    )}
  </div>
</div>

<style>
  .folders {
    display: flex;
    flex-direction: column;
    gap: 26px;
  }

  .head {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    text-align: center;
  }

  h1 {
    margin: 0;
    font-family: var(--font-display);
    font-size: 3rem;
    line-height: 1;
    letter-spacing: -0.03em;
  }

  .head p {
    margin: 0;
    color: var(--text-3);
    font-size: 1rem;
  }

  .cards {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(360px, 100%), 1fr));
    gap: 20px;
  }

  section {
    display: flex;
    flex-direction: column;
    overflow: hidden;
    border: 1px solid var(--white-07);
    border-radius: 22px;
    background: var(--surface-raised);
  }

  .hero {
    position: relative;
    display: flex;
    height: 150px;
    overflow: hidden;
    justify-content: center;
    align-items: flex-end;
    padding-bottom: 8px;
    box-sizing: border-box;
    background: #111116;
  }

  .hero::after {
    position: absolute;
    inset: 0;
    background: linear-gradient(180deg, transparent 30%, var(--surface-raised));
    content: '';
  }

  .cover,
  .book {
    position: relative;
    flex: none;
    overflow: hidden;
    box-shadow: 0 12px 30px rgba(0, 0, 0, 0.5);
  }

  .cover {
    width: 116px;
    height: 116px;
    margin: 0 -18px;
    border-radius: var(--radius-xl);
  }

  .book {
    width: 78px;
    height: 116px;
    margin: 0 4px;
    border-radius: 4px 10px 10px 4px;
  }

  .cover > span,
  .book > span {
    position: absolute;
  }

  .body {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 16px;
    margin-top: -26px;
    padding: 0 24px 24px;
  }

  .name {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .icon {
    display: grid;
    flex: none;
    width: 44px;
    height: 44px;
    place-items: center;
    border-radius: var(--radius-2xl);
    background: var(--surface-elevated);
    color: var(--accent);
  }

  h2 {
    margin: 0;
    font-family: var(--font-display);
    font-size: 1.5rem;
    letter-spacing: var(--tracking-display);
  }

  .name p,
  .none {
    margin: 0;
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }

  .folder {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .label {
    margin: 0;
    color: var(--text-3);
    font-size: var(--font-size-md);
    font-weight: 600;
  }

  .path {
    display: flex;
    align-items: flex-start;
    gap: 10px;
  }

  code {
    flex: 1;
    min-width: 0;
    padding: 13px 14px;
    border: 1px solid color-mix(in srgb, var(--accent) 55%, transparent);
    border-radius: var(--radius-xl);
    background: var(--surface-field);
    font-family: var(--font-mono);
    font-size: var(--font-size-base);
    overflow-wrap: anywhere;
  }

  .state {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    margin: 0;
    color: var(--accent);
    font-size: var(--font-size-md);
  }

  .state :global(svg) {
    flex: none;
    margin-top: 1px;
  }

  code.bad {
    border-color: var(--danger);
  }

  .state.bad {
    color: var(--danger);
  }
</style>
