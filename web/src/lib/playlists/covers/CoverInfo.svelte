<script lang="ts">
  import { m } from '../../paraglide/messages';
  import Button from '../../components/Button.svelte';
  import type { Kind, Availability } from './panel';
  import Unavailable from './Unavailable.svelte';
  let {
    src,
    available,
    admin,
    selected,
    busy,
    chooseFile
  }: {
    src: Kind;
    available: Availability;
    admin: boolean;
    selected: boolean;
    busy: boolean;
    chooseFile: () => void;
  } = $props();
</script>

<div class="info">
  {#if src === 'auto'}
    <h3>{m.cover_auto_title()}</h3>
    <p>{m.cover_auto_text()}</p>
    <p class="note">{m.cover_auto_note()}</p>
  {:else if src === 'upload'}
    <h3>{m.cover_kind_upload()}</h3>
    <p>{m.cover_upload_text()}</p>
    <p class="note">{m.cover_upload_note()}</p>
    {#if selected}<Button icon="upload" disabled={busy} onclick={chooseFile}>
        {m.cover_upload_another()}
      </Button>{/if}
  {:else if available !== 'available'}
    <p><Unavailable {available} {admin} /></p>
  {/if}
</div>

<style>
  .info {
    display: flex;
    align-items: flex-start;
    flex-direction: column;
    gap: 10px;
  }
  h3 {
    margin: 0;
    font: 700 16px/1.45 var(--font-ui);
    letter-spacing: normal;
  }
  p {
    margin: 0;
    color: var(--text-muted);
  }
  .note {
    color: var(--text-subtle);
    font-size: 13px;
  }
  .info :global(.btn) {
    min-height: 40px;
    border: 1px solid rgba(255, 255, 255, 0.22);
  }
</style>
