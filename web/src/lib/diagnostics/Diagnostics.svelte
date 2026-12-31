<script lang="ts">
  import { appBook } from '../audiobooks/player.svelte';
  import Button from '../components/Button.svelte';
  import Dialog from '../components/Dialog.svelte';
  import { m } from '../paraglide/messages';
  import { appPlayer } from '../player/app';
  import { appRadio } from '../radio/listen.svelte';
  import Report from './Report.svelte';
  import { download } from './report';
  import { diagnostics } from './session.svelte';

  function start() {
    diagnostics.start();
    appPlayer().engine.observeMusic();
    appBook().observeBook();
    appRadio().observeRadio();
    diagnostics.open = false;
  }

  function focusBack() {
    return (
      document.querySelector<HTMLElement>('.drawer .user-button') ??
      document.querySelector<HTMLElement>('.diagnostics-status') ??
      document.querySelector<HTMLElement>(
        matchMedia('(max-width: 800px)').matches ? '.drawer-button' : '.side .user-button'
      ) ??
      undefined
    );
  }
</script>

<svelte:window onpagehide={() => diagnostics.discard()} />
<svelte:document onvisibilitychange={() => diagnostics.check()} />

<Dialog
  bind:open={diagnostics.open}
  title={m.diagnostics_title()}
  description={diagnostics.result ? m.diagnostics_review() : m.diagnostics_description()}
  closeLabel={m.close()}
  returnFocus={focusBack}
>
  <p>{m.diagnostics_privacy()}</p>
  <div role="status">
    {#if diagnostics.running}
      {m.diagnostics_active()}
    {:else if diagnostics.result}
      {m.diagnostics_ready()}
    {/if}
  </div>
  {#if diagnostics.result}
    <Report result={diagnostics.result} />
  {/if}
  {#snippet footer()}
    {#if diagnostics.running}
      <Button variant="primary" onclick={() => diagnostics.stop()}>{m.diagnostics_stop()}</Button>
    {:else if diagnostics.result}
      <Button onclick={() => diagnostics.discard()}>{m.diagnostics_discard()}</Button>
      <Button
        variant="primary"
        icon="download"
        onclick={() => diagnostics.result && download(diagnostics.result)}
      >
        {m.diagnostics_download()}
      </Button>
    {:else}
      <Button onclick={() => (diagnostics.open = false)}>{m.cancel()}</Button>
      <Button variant="primary" onclick={start}>{m.diagnostics_start()}</Button>
    {/if}
  {/snippet}
</Dialog>

<style>
  p {
    margin: 0;
    color: var(--text-muted);
    font-size: var(--font-size-sm);
  }
</style>
