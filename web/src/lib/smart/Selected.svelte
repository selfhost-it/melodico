<script lang="ts">
  import Button from '../components/Button.svelte';
  import { formatDuration, formatNumber, numberFormat } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import { getLocale } from '../paraglide/runtime';
  import type { SmartPreview } from './queries';

  /**
   * "Selezionati dalle regole": the tracks of the playlist out of the library,
   * their length and share, and "Salva playlist smart" and "Annulla".
   */
  let {
    preview,
    library,
    limit,
    saving,
    onsave,
    oncancel
  }: {
    preview: SmartPreview | undefined;
    library: number | undefined;
    limit: number | null;
    saving: boolean;
    onsave: () => void;
    oncancel: () => void;
  } = $props();

  const total = $derived(preview?.total ?? 0);
  // "12%", and "3,4%" under 10%: one decimal where a round number would say 0.
  const share = $derived.by(() => {
    if (!library) return '';
    const part = total / library;
    const digits = part < 0.1 ? 1 : 0;
    return numberFormat(getLocale(), {
      style: 'percent',
      maximumFractionDigits: digits
    }).format(part);
  });
  const limited = $derived(limit !== null && (preview?.matched ?? 0) > limit);
</script>

<aside class="selected" aria-label={m.smart_selected()}>
  <p class="label">{m.smart_selected()}</p>
  <p class="count">
    <span class="n num">{formatNumber(total)}</span>
    <span>{m.smart_of_total({ total: formatNumber(library ?? 0) })}</span>
  </p>
  <p class="meta">
    {m.smart_share({ duration: formatDuration((preview?.duration_ms ?? 0) / 1000), share })}{limited
      ? m.smart_limited({ limit: limit ?? 0 })
      : ''}
  </p>
  <div class="buttons">
    <Button variant="primary" size="lg" disabled={saving || !preview} onclick={onsave}>
      {m.smart_save()}
    </Button>
    <Button size="lg" onclick={oncancel}>{m.cancel()}</Button>
  </div>
</aside>

<style>
  .selected {
    position: sticky;
    top: calc(var(--topbar-height) + var(--space-6));
    display: flex;
    flex-direction: column;
    gap: var(--space-2);
    padding: var(--space-6);
    border: 1px solid var(--white-08);
    border-radius: var(--radius-panel);
    background: var(--white-04);
  }

  p {
    margin: 0;
  }

  .label {
    color: var(--text-muted);
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: var(--tracking-label);
    text-transform: uppercase;
  }

  .count {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: var(--space-2);
    color: var(--text-3);
  }

  .n {
    color: var(--accent);
    font-family: var(--font-display);
    font-size: var(--font-size-stat);
    font-weight: 700;
    line-height: 1;
  }

  .meta {
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }

  @media (max-width: 480px) {
    .selected {
      position: static;
      padding: var(--space-4);
    }

    .buttons :global(.btn) {
      max-width: 100%;
      white-space: normal;
    }
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-3);
    margin-top: var(--space-4);
  }
</style>
