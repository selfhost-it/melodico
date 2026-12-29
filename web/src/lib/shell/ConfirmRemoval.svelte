<script lang="ts">
  import Button from '../components/Button.svelte';
  import Dialog from '../components/Dialog.svelte';
  import { formatNumber } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import type { ScanWarning } from './scan';

  let {
    warning,
    days,
    disabled,
    onconfirm
  }: {
    warning: ScanWarning;
    days?: number | null;
    disabled: boolean;
    onconfirm: () => void;
  } = $props();

  let open = $state(false);
  let actions = $state<HTMLDivElement>();
  const music = $derived(warning.library === 'music');
  const count = $derived(warning.refusal.missing);
</script>

<Dialog
  bind:open
  initialFocus={() => actions?.querySelector('button') ?? undefined}
  title={music ? m.removal_music_title() : m.removal_books_title()}
  description={music
    ? m.removal_music({ count: m.tracks_count({ count }) })
    : m.removal_books({ count: formatNumber(count) })}
  closeLabel={m.close()}
>
  {#snippet trigger(props)}
    <button type="button" class="scan-action" {...props} {disabled}>{m.removal_open()}</button>
  {/snippet}
  {#if music && days != null}
    <p>{days === 0 ? m.removal_immediate() : m.removal_recovery({ count: days })}</p>
  {/if}
  <p>{m.removal_once()}</p>
  <div class="actions" bind:this={actions}>
    <Button onclick={() => (open = false)}>{m.cancel()}</Button>
    <Button
      variant="primary"
      {disabled}
      onclick={() => {
        open = false;
        onconfirm();
      }}
    >
      {m.removal_confirm()}
    </Button>
  </div>
</Dialog>

<style>
  p {
    margin: 0;
    color: var(--text-2);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: var(--space-2);
  }

  .actions :global(.btn) {
    max-width: 100%;
    padding-inline: var(--space-3);
    white-space: normal;
  }
</style>
