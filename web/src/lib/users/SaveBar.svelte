<script lang="ts">
  import { m } from '../paraglide/messages';
  let {
    name,
    dirty,
    saving,
    onsave,
    oncancel
  }: {
    name: string;
    dirty: boolean;
    saving: boolean;
    onsave: () => void;
    oncancel: () => void;
  } = $props();
</script>

<div class:bar={dirty} class:visually-hidden={!dirty}>
  <span role="status">{dirty ? m.users_unsaved({ name }) : ''}</span>
  {#if dirty}
    <button type="button" disabled={saving} onclick={oncancel}>{m.users_cancel()}</button>
    <button type="button" disabled={saving} onclick={onsave}>{m.save()}</button>
  {/if}
</div>

<style>
  .bar {
    position: sticky;
    bottom: 16px;
    z-index: 1;
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 12px;
    padding: 12px 12px 12px 18px;
    border-radius: var(--radius-full);
    background: var(--text);
    color: var(--bg);
    box-shadow: var(--shadow-card);
    font-weight: 600;
  }
  span {
    flex: 1;
  }
  button {
    min-height: 40px;
    padding-inline: 18px;
    border: 0;
    border-radius: var(--radius-full);
    background: transparent;
    color: inherit;
    font: inherit;
    cursor: pointer;
  }
  button:last-child {
    background: var(--bg);
    color: var(--text);
  }
  button:focus-visible {
    outline-color: var(--bg);
  }
  @media (max-width: 600px) {
    .bar {
      border-radius: var(--radius-panel);
      padding: 12px;
      gap: 6px;
    }
    span {
      flex-basis: 100%;
    }
    button {
      padding-inline: 12px;
    }
  }
</style>
