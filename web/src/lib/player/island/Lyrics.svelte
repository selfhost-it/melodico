<script lang="ts">
  import { resolve } from '$app/paths';
  import { untrack } from 'svelte';
  import Icon from '../../components/Icon.svelte';
  import { m } from '../../paraglide/messages';
  import { meQuery } from '../../shell/session';
  import type { Player } from '../player.svelte';
  import { localLyrics, type LyricImports } from './lyrics-query.svelte';
  import LyricsReview from './LyricsReview.svelte';
  import TimedLyrics from './TimedLyrics.svelte';

  let {
    id,
    player,
    lyrics,
    onclose
  }: {
    id: number;
    player: Player;
    lyrics: LyricImports;
    onclose: () => void;
  } = $props();

  // Mounted only while the tab is visible and keyed by the track.
  const me = meQuery();
  const read = localLyrics(untrack(() => id));
  const data = $derived(read.data);
  // A settings change can disable lookups on this same track after an earlier import failed.
  const remoteError = $derived(
    (lyrics.failed && data?.mode !== 'off') || data?.status === 'unavailable'
  );
  const disabled = $derived(
    data?.status === 'missing' && data.mode === 'off' && !data.source && read.fetchStatus === 'idle'
  );
  const source = $derived({
    embedded: m.lyrics_embedded(),
    album: m.lyrics_album(),
    external: m.lyrics_external(),
    lrclib: m.lyrics_lrclib()
  });

  function restore(node: HTMLElement) {
    const top = lyrics.view.top;
    if (!top) return;
    // The tab can still be hidden while its content is mounting.
    const frame = requestAnimationFrame(() => {
      node.scrollTop = top;
    });
    return { destroy: () => cancelAnimationFrame(frame) };
  }

  function plainKeys(event: KeyboardEvent) {
    // Let the browser scroll this text without also changing the player's volume.
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') event.stopPropagation();
  }
</script>

{#snippet attribution()}
  <div class="attribution">
    {#if data?.source}<div>{source[data.source]}</div>{/if}
    {m.lyrics_copyright()}
  </div>
{/snippet}

{#if data?.status === 'found'}
  {#if data.synced}
    <TimedLyrics {player} lines={data.lines} seek={lyrics.view.seek} {attribution} />
  {:else}
    <!-- Scrollable text needs keyboard focus. The browser handles navigation within the text. -->
    <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
    <div
      class="lyrics-scroll plain"
      role="group"
      aria-label={m.lyrics_plain()}
      tabindex="0"
      use:restore
      onscroll={(event) => (lyrics.view.top = event.currentTarget.scrollTop)}
      onkeydown={plainKeys}
    >
      <div class="caption">{m.lyrics_plain()}</div>
      {#each data.lines
        .map((line) => line.value)
        .join('\n')
        .split(/\n{2,}/) as stanza, i (i)}
        <p>{stanza}</p>
      {/each}
      {@render attribution()}
    </div>
  {/if}
  {#if me.data?.role === 'admin' && (data.can_search || data.timing_warning_ms)}
    <LyricsReview {id} search={data.can_search} warning={!!data.timing_warning_ms} />
  {/if}
{:else if data?.status === 'instrumental'}
  <div class="state"><Icon name="track" size={28} />{m.lyrics_instrumental()}</div>
{:else if lyrics.busy || read.isPending}
  <div
    class="loading"
    class:local={!lyrics.busy}
    aria-busy="true"
    aria-label={m.lyrics_busy()}
    role="group"
  >
    {#if lyrics.busy}{m.lyrics_busy()}{/if}
    {#each lyrics.busy ? [84, 48, 74, 56] : [62, 84, 48, 74, 56] as width (width)}
      <span style:width="{width}%"></span>
    {/each}
  </div>
{:else if read.isError || (data?.status === 'unavailable' && !data.can_fetch)}
  <div class="state">
    {m.lyrics_error()}
    <button type="button" class="btn" onclick={() => read.refetch()}>{m.state_retry()}</button>
  </div>
{:else if disabled}
  <div class="state disabled">
    {m.lyrics_disabled()}
    {#if me.data?.role === 'admin'}
      <small>{m.lyrics_disabled_admin()}</small>
      <!-- A fragment link within Services does not trigger afterNavigate. -->
      <a
        class="btn"
        href="{resolve('/(app)/settings/[...section]', { section: 'services' })}#lyrics"
        onclick={onclose}
      >
        {m.lyrics_settings()}
      </a>
    {:else}
      <small>{m.lyrics_disabled_listener()}</small>
    {/if}
  </div>
{:else}
  <div class="state">
    {remoteError
      ? m.lyrics_offline()
      : data?.source === 'lrclib'
        ? m.lyrics_none()
        : m.lyrics_missing()}
    {#if data?.can_fetch}
      <button type="button" class="btn" onclick={() => lyrics.request(id)}>
        {remoteError ? m.state_retry() : m.lyrics_search()}
      </button>
    {/if}
  </div>
{/if}

<style>
  :global(.song-lyrics .lyrics-scroll) {
    position: relative;
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overscroll-behavior: contain;
    padding: 12px 0 44px;
    scrollbar-width: thin;
    scrollbar-color: rgba(255, 255, 255, 0.2) transparent;
    mask-image: linear-gradient(transparent, black 24px, black calc(100% - 40px), transparent);
    outline-offset: -3px;
  }

  .caption,
  .attribution {
    color: var(--text-muted);
    font-size: 11px;
    line-height: 1.6;
  }

  .caption {
    margin: 0 12px 14px;
  }

  .attribution {
    margin: 18px 12px 0;
    padding-top: 12px;
    border-top: 1px solid var(--white-08);
  }

  .plain p {
    margin: 0 12px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    color: var(--text-2);
    font-size: 15px;
    line-height: 24px;
  }

  .plain p + p {
    margin-top: 20px;
  }

  .state {
    display: flex;
    flex-direction: column;
    flex: 1;
    gap: 14px;
    align-items: center;
    justify-content: center;
    text-align: center;
    color: var(--text);
    font: 600 15px var(--font-ui);
  }

  .state.disabled {
    gap: 8px;
  }

  .state small {
    color: var(--text-muted);
    font: 400 13px/1.35 var(--font-ui);
  }

  .state .btn {
    border: 1px solid var(--white-30);
    border-radius: 999px;
    background: rgba(11, 11, 15, 0.25);
    padding: 0 20px;
    min-height: 44px;
    font: 600 14px var(--font-ui);
    color: var(--text);
  }

  .loading {
    display: flex;
    flex-direction: column;
    gap: 24px;
    padding: 21px 12px 0;
    color: var(--text-3);
    font-size: 13px;
  }

  .loading.local {
    animation: wait 300ms step-end;
  }
  @keyframes wait {
    from {
      opacity: 0;
    }
    to {
      opacity: 1;
    }
  }

  .loading span {
    display: block;
    height: 20px;
    border-radius: 6px;
    background: var(--white-08);
  }

  @media (prefers-reduced-motion: no-preference) {
    .loading span {
      background: linear-gradient(
        100deg,
        var(--white-08) 30%,
        var(--white-12) 50%,
        var(--white-08) 70%
      );
      background-size: 200% 100%;
      animation: shimmer 1.4s linear infinite;
    }
  }

  @keyframes shimmer {
    from {
      background-position: 100% 0;
    }
    to {
      background-position: -100% 0;
    }
  }
</style>
