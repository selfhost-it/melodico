<script lang="ts">
  import { onMount } from 'svelte';
  import { live } from '../api/events.svelte';
  import type { components } from '../api/schema';
  import Icon from '../components/Icon.svelte';
  import ProgressBar from '../components/ProgressBar.svelte';
  import { m } from '../paraglide/messages';
  import { setupScan } from '../shell/scan';
  import { listen, scanQuery } from '../shell/session';

  type Folder = components['schemas']['ServerFolder'];

  /**
   * Step 4 of the setup: what was set up, and the first scan of the library as the
   * sidebar shows it, from the events and from `GET /api/library/scan`.
   */
  let {
    music,
    audiobooks,
    username,
    email
  }: { music?: Folder | null; audiobooks?: Folder | null; username: string; email: string } =
    $props();

  const query = scanQuery(true);
  onMount(listen);
  const scan = $derived(setupScan(query.data, live.jobs.scan));
  const title = $derived(
    {
      running: m.setup_scan_running,
      done: m.setup_scan_done,
      failed: m.setup_scan_failed,
      waiting: m.setup_scan_waiting
    }[scan.state]()
  );

  const recap = $derived([
    { key: m.setup_recap_music(), value: music?.path, mono: true },
    { key: m.setup_recap_audiobooks(), value: audiobooks?.path, mono: true },
    { key: m.setup_step_admin(), value: username, mono: false },
    { key: m.setup_recap_email(), value: email, mono: false }
  ]);
</script>

<div class="finish">
  <span class="done" aria-hidden="true"><Icon name="check" size={32} /></span>
  <div class="head">
    <h1 class="page-title" tabindex="-1">{m.setup_done_title()}</h1>
    <p>{m.setup_done_intro()}</p>
  </div>
  <dl>
    {#each recap as { key, value, mono } (key)}
      <div>
        <dt>{key}</dt>
        <dd class:mono={mono && value}>{value || m.setup_none()}</dd>
      </div>
    {/each}
  </dl>
  <div class="scan">
    <div class="line">
      <!-- Only the title speaks: the count changes with every file. -->
      <p class="title" role="status">{title}</p>
      {#if scan.state === 'running' && scan.files}
        <p class="count">{m.setup_scan_files({ done: scan.filesDone, total: scan.files })}</p>
      {/if}
    </div>
    {#if scan.state === 'running'}
      <ProgressBar value={scan.percent} label={m.scan_progress()} />
      <p class="note">{m.setup_scan_note()}</p>
    {:else if scan.state === 'done'}
      <ProgressBar value={100} label={m.scan_progress()} />
      <p class="note">{m.setup_scan_albums({ count: scan.albumsAdded })}</p>
    {/if}
  </div>
</div>

<style>
  .finish {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 28px;
    width: 100%;
    max-width: 640px;
    margin: 0 auto;
  }

  .done {
    display: grid;
    width: 64px;
    height: 64px;
    place-items: center;
    border-radius: 50%;
    background: var(--accent);
    color: var(--on-accent);
  }

  .done :global(svg) {
    stroke-width: 2.8;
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
    font-size: clamp(3rem, 15vw, 4rem);
    line-height: 1;
    letter-spacing: -0.03em;
  }

  .head p {
    margin: 0;
    color: var(--text-3);
    font-size: 1.125rem;
  }

  dl {
    box-sizing: border-box;
    width: 100%;
    margin: 0;
    padding: 8px 22px;
    border: 1px solid var(--white-07);
    border-radius: 22px;
    background: var(--surface-raised);
    font-size: var(--font-size-base);
  }

  dl div {
    display: flex;
    justify-content: space-between;
    gap: 20px;
    padding: 14px 0;
    border-bottom: 1px solid var(--white-06);
  }

  dl div:last-child {
    border-bottom: 0;
  }

  dt {
    color: var(--text-muted);
  }

  dd {
    margin: 0;
    font-weight: 600;
    text-align: right;
    overflow-wrap: anywhere;
  }

  .mono {
    font-family: var(--font-mono);
  }

  .scan {
    display: flex;
    flex-direction: column;
    gap: 10px;
    width: 100%;
  }

  .line {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    gap: 4px 12px;
    font-size: var(--font-size-base);
  }

  .scan p {
    margin: 0;
  }

  .title {
    font-weight: 600;
  }

  .count {
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
  }

  .note {
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }
</style>
