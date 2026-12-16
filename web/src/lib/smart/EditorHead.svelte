<script lang="ts">
  import { resolve } from '$app/paths';
  import { tick } from 'svelte';
  import Button from '../components/Button.svelte';
  import Icon from '../components/Icon.svelte';
  import { m } from '../paraglide/messages';
  import type { Editor } from './editor.svelte';

  /**
   * The head of the rules editor: the path back to the playlists, the name with
   * "Rinomina", and whether the rules or the user chose it.
   */
  let { editor, title, suggested }: { editor: Editor; title: string; suggested: string } = $props();

  let renaming = $state(false);
  let draft = $state('');
  let field: HTMLInputElement | undefined = $state();
  const name = $derived(editor.name ?? suggested);

  async function start() {
    draft = name;
    renaming = true;
    await tick();
    field?.select();
  }

  // The name follows each key, so "Salva" keeps what is written even before it is confirmed.
  const typed = () => (editor.name = draft.trim() || null);

  function done(event: SubmitEvent) {
    event.preventDefault();
    typed();
    renaming = false;
  }
</script>

<svelte:head><title>{m.page_title({ page: title })}</title></svelte:head>

<nav class="crumbs" aria-label={m.folders_breadcrumb()}>
  <a href={resolve('/(app)/playlists')}>{m.nav_playlists()}</a>
  <span aria-hidden="true">/</span>
  <span aria-current="page">{title}</span>
</nav>
<header class="head">
  <span class="icon" aria-hidden="true"><Icon name="smart" size={28} /></span>
  <div class="name">
    <p class="label">{m.smart_name_label()}</p>
    {#if renaming}
      <form onsubmit={done}>
        <label class="visually-hidden" for="smart-name">{m.smart_name_field()}</label>
        <input
          id="smart-name"
          type="text"
          maxlength="200"
          bind:value={draft}
          bind:this={field}
          oninput={typed}
        />
        <Button
          variant="icon"
          size="lg"
          class="confirm"
          type="submit"
          icon="check"
          label={m.smart_name_confirm()}
        />
      </form>
    {:else}
      <div class="title">
        <h1 class="page-title" tabindex="-1">{name}</h1>
        <Button icon="edit" onclick={() => void start()}>{m.playlist_rename()}</Button>
      </div>
    {/if}
    <p class="hint">{editor.name === null ? m.smart_name_suggested() : m.smart_name_chosen()}</p>
  </div>
</header>

<style>
  .crumbs {
    display: flex;
    gap: var(--space-2);
    margin-bottom: var(--space-4);
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }

  .crumbs a {
    color: inherit;
  }

  .head {
    display: flex;
    align-items: flex-start;
    gap: var(--space-5);
    margin-bottom: var(--space-6);
  }

  .icon {
    display: grid;
    flex: none;
    place-items: center;
    width: 64px;
    height: 64px;
    border-radius: var(--radius-xl);
    background: var(--white-06);
    color: var(--accent);
  }

  .name {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: var(--space-2);
    min-width: 0;
  }

  .label {
    margin: 0;
    color: var(--text-muted);
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: var(--tracking-label);
    text-transform: uppercase;
  }

  .title,
  form {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-3);
  }

  /* The field and its round accent confirm stay on one row. */
  form {
    flex-wrap: nowrap;
  }

  h1 {
    margin: 0;
    font-size: var(--font-size-h1);
    line-height: 1.05;
    overflow-wrap: anywhere;
  }

  input {
    flex: 1;
    box-sizing: border-box;
    min-width: 0;
    max-width: 640px;
    height: var(--control-height-lg);
    padding: 0 var(--space-4);
    border: 1px solid var(--white-14);
    border-radius: var(--radius-md);
    background: var(--surface-field);
    color: var(--text);
    font: inherit;
    font-size: var(--font-size-h3);
  }

  form :global(.confirm) {
    flex: none;
    background: var(--accent);
    color: var(--on-accent);
  }

  form :global(.confirm:hover:not(:disabled)) {
    background: var(--accent);
    color: var(--on-accent);
    filter: brightness(1.08);
  }

  .hint {
    margin: 0;
    color: var(--text-subtle);
    font-size: var(--font-size-sm);
  }
</style>
