<script lang="ts">
  import { tick } from 'svelte';
  import { api, ApiError, keys, queryClient } from '../api';
  import { playsChanged } from '../api/queries';
  import Button from '../components/Button.svelte';
  import Switch from '../components/Switch.svelte';
  import { toast } from '../components/toast.svelte';
  import { m } from '../paraglide/messages';
  import { savePrefs, type Prefs } from '../shell/session';

  let { prefs }: { prefs: Prefs } = $props();
  const id = $props.id();
  const cards = $derived({ week: m.home_week(), rhythm: m.home_rhythm() });
  let confirming = $state(false);
  let busy = $state(false);
  const refresh = () => queryClient.invalidateQueries({ queryKey: keys.home });

  async function toggle(listening_stats: boolean) {
    await savePrefs({ listening_stats });
    await refresh();
  }

  async function confirm(open: boolean) {
    confirming = open;
    await tick();
    document.getElementById(id + (open ? '-cancel' : '-ask'))?.focus();
  }

  async function clear() {
    if (busy) return;
    busy = true;
    let cleared = false;
    try {
      await api.DELETE('/api/me/plays');
      cleared = true;
    } catch (error) {
      if (!(error instanceof ApiError && error.status === 403)) toast(m.history_clear_failed());
    } finally {
      busy = false;
    }
    if (cleared) {
      playsChanged(queryClient);
      void queryClient.invalidateQueries({ queryKey: keys.playlists, exact: true });
      void refresh();
      toast(m.history_cleared());
    }
    await confirm(!cleared);
  }
</script>

<section aria-labelledby={id}>
  <div class="intro">
    <h2 {id}>{m.history_title()}</h2>
    <p>{m.history_intro(cards)}</p>
  </div>
  <div class="controls">
    <Switch
      label={m.history_stats()}
      description={m.history_stats_hint(cards)}
      bind:checked={() => prefs.listening_stats, toggle}
    />
    {#if confirming}
      <div
        role="alertdialog"
        tabindex="-1"
        aria-labelledby="{id}-question"
        aria-describedby="{id}-warning"
        onkeydown={(event) => {
          if (event.key === 'Escape' && !busy) {
            event.stopPropagation();
            void confirm(false);
          }
        }}
      >
        <strong id="{id}-question">{m.history_question()}</strong>
        <p id="{id}-warning">{m.history_warning()}</p>
        <div class="actions">
          <Button id="{id}-cancel" disabled={busy} onclick={() => confirm(false)}>
            {m.cancel()}
          </Button>
          <Button class="clear" disabled={busy} onclick={clear}>{m.history_confirm()}</Button>
        </div>
      </div>
    {:else}
      <div><Button id="{id}-ask" onclick={() => confirm(true)}>{m.history_clear()}</Button></div>
    {/if}
  </div>
</section>

<style>
  section {
    grid-column: 1/-1;
    display: flex;
    flex-wrap: wrap;
    gap: 20px 40px;
    padding: var(--space-5);
    border: 1px solid var(--white-07);
    border-radius: var(--radius-panel);
    background: var(--surface-raised);
  }
  .intro,
  .controls {
    flex: 1 1 360px;
    min-width: 0;
  }
  h2 {
    margin: 0 0 6px;
    font: 700 var(--font-size-h4)/1.1 var(--font-display);
    letter-spacing: var(--tracking-display);
  }
  p {
    margin: 0;
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }
  .controls,
  [role='alertdialog'] {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  [role='alertdialog'] {
    padding: 14px 16px;
    border: 1px solid var(--danger-border);
    background: var(--danger-bg);
    border-radius: var(--radius-2xl);
  }
  [role='alertdialog'] p {
    color: var(--text-3);
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
  }
  .actions :global(.clear) {
    background: var(--danger);
    color: var(--bg);
  }
</style>
