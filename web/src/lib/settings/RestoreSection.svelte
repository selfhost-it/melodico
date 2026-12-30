<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { api, ApiError, live } from '../api';
  import Button from '../components/Button.svelte';
  import Icon from '../components/Icon.svelte';
  import { toast } from '../components/toast.svelte';
  import { formatDayTime, formatNumber } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import { canRestore, type Snapshot } from './restore';
  import { onRestoreEnd, pending, setRestoreJob } from './restore-session.svelte';
  import { fromSeconds, type ServerAdminInfo } from './settings';

  let { server, onrestored }: { server: ServerAdminInfo; onrestored: () => void } = $props();
  const backups = $derived(server.backups);

  const id = $props.id();
  let progress = $state<HTMLDivElement>();
  let cancelButton = $state<HTMLButtonElement>();
  let chosen = $state<Snapshot>();
  const running = $derived(!!pending.starting || !!pending.job);
  const when = (snapshot: Snapshot) => formatDayTime(fromSeconds(snapshot.at));

  async function ask() {
    // A concurrent backup must not change the file under an open confirmation.
    if (!canRestore(backups.latest)) return;
    chosen = backups.latest;
    await tick();
    cancelButton?.focus();
  }

  async function close() {
    chosen = undefined;
    await tick();
    // On success Configuration has rebuilt the forms, including this button.
    document.getElementById('restore-backup')?.focus();
  }

  async function start() {
    if (!chosen || running) return;
    const attempt = Symbol();
    pending.starting = attempt;
    delete live.ended.restore;
    try {
      const { file } = chosen;
      await tick();
      progress?.focus();
      const info = await api.GET('/api/server/info', { cache: 'no-store' });
      if (pending.starting !== attempt) return;
      const bootId = info.data?.admin?.boot_id;
      if (!bootId) throw new Error('Missing server process identifier');
      const { data } = await api.POST('/api/admin/restore', { body: { file } });
      if (pending.starting === attempt) setRestoreJob({ id: data!.job_id, file, bootId });
    } catch (error) {
      if (pending.starting !== attempt) return;
      setRestoreJob(undefined);
      const status = error instanceof ApiError ? error.status : 0;
      if (status === 404) toast(m.restore_gone());
      else if (status === 409) toast(m.settings_job_running());
      else if (status !== 401 && status !== 403) toast(m.settings_job_failed());
      await close();
    }
  }

  onMount(() =>
    onRestoreEnd((restored) => {
      if (restored) onrestored();
      void close();
    })
  );
</script>

<div class="restore">
  <div>
    <h3 id="{id}-title">{m.restore_title()}</h3>
    <p>{m.restore_intro()}</p>
  </div>
  <div class="choice">
    <div
      class="source"
      class:available={!!backups.latest}
      role="group"
      aria-labelledby="{id}-title {id}-source"
      aria-disabled={!backups.latest}
    >
      <strong id="{id}-source">{m.restore_source()}</strong>
      <span>
        {backups.latest
          ? m.restore_meta({ when: when(backups.latest), count: formatNumber(backups.count) })
          : m.settings_no_backup()}
      </span>
    </div>
    <div
      class:progress={running}
      class:visually-hidden={!running}
      role="status"
      aria-label={m.restore_title()}
      tabindex="-1"
      bind:this={progress}
    >
      {#if running}
        <p>{m.restore_running()}</p>
        <div class="track" role="progressbar" aria-label={m.restore_progress()}>
          <div class="fill"></div>
        </div>
      {/if}
    </div>
    {#if !running && chosen}
      <div
        class="confirm"
        role="alertdialog"
        tabindex="-1"
        aria-labelledby="{id}-question"
        aria-describedby="{id}-warning"
        onkeydown={(event) => {
          if (event.key === 'Escape') void close();
        }}
      >
        <strong id="{id}-question">{m.restore_question({ when: when(chosen) })}</strong>
        <p id="{id}-warning">{m.restore_warning()}</p>
        <div class="actions">
          <button class="btn btn-secondary" type="button" bind:this={cancelButton} onclick={close}>
            {m.cancel()}
          </button>
          <Button class="danger" variant="primary" onclick={start}>{m.restore_now()}</Button>
        </div>
      </div>
    {:else if !running}
      <div>
        <button
          id="restore-backup"
          type="button"
          class="btn btn-secondary"
          disabled={!canRestore(backups.latest)}
          onclick={ask}
        >
          <Icon name="restore" size={18} />
          {m.restore_open()}
        </button>
      </div>
    {/if}
  </div>
</div>

<style>
  .choice {
    display: flex;
    align-items: center;
    gap: var(--space-4);
    flex-wrap: wrap;
  }
  .choice > .confirm,
  .choice > .progress {
    flex-basis: 100%;
  }

  .restore,
  .source,
  .confirm,
  .progress {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  h3 {
    margin: 0 0 var(--space-1);
    font-size: 1rem;
    font-weight: 700;
  }

  p {
    margin: 0;
    font-size: var(--font-size-md);
    color: var(--text-muted);
  }

  .source {
    box-sizing: border-box;
    flex: 1 1 16rem;
    gap: 2px;
    padding: var(--space-3) 14px;
    border: 1px solid var(--white-12);
    border-radius: var(--radius-2xl);
  }

  .available {
    background: color-mix(in srgb, var(--accent) 6%, transparent);
    border-color: color-mix(in srgb, var(--accent) 50%, transparent);
  }

  .source[aria-disabled='true'] {
    opacity: 0.5;
    cursor: not-allowed;
  }

  .source strong {
    font-weight: 600;
  }

  .source span {
    font-size: var(--font-size-sm);
    color: var(--text-muted);
  }

  .confirm {
    gap: var(--space-3);
    padding: 14px var(--space-4);
    border-radius: var(--radius-2xl);
    background: var(--danger-bg);
    border: 1px solid var(--danger-border);
  }

  .confirm p,
  .progress p {
    color: var(--text-2);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
  }

  @media (max-width: 400px) {
    .actions {
      flex-direction: column;
      align-items: flex-start;
    }
  }

  .actions :global(.danger) {
    background: var(--danger);
  }

  .progress {
    gap: var(--space-2);
    max-width: 28rem;
  }

  .progress p {
    font-size: var(--font-size-sm);
  }

  .track {
    height: 4px;
    background: var(--white-12);
    border-radius: var(--radius-xs);
    overflow: hidden;
  }

  .fill {
    width: 40%;
    height: 100%;
    border-radius: inherit;
    background: var(--accent);
  }

  @media (prefers-reduced-motion: no-preference) {
    .fill {
      animation: restore 1.2s ease-in-out infinite;
    }
  }

  @keyframes restore {
    from {
      transform: translateX(-100%);
    }
    to {
      transform: translateX(250%);
    }
  }
</style>
