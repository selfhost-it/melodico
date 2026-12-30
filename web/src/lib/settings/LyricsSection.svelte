<script lang="ts">
  import Button from '../components/Button.svelte';
  import Select from '../components/Select.svelte';
  import { m } from '../paraglide/messages';
  import Section from '../profile/Section.svelte';
  import { settingsHref } from './tabs';
  import { destinationName } from './storage/destinations';
  import { saveSettings, type Settings } from './settings';

  let { settings, configured }: { settings: Settings; configured: boolean } = $props();
  const modes = $derived([
    { value: 'off', label: m.settings_lyrics_off() },
    { value: 'on_demand', label: m.settings_lyrics_on_demand() },
    { value: 'automatic', label: m.settings_lyrics_automatic() }
  ]);
  let mode = $derived(settings.lyrics.mode);
  const storage = $derived(settings.storage.music.lyrics);
  let busy = $state(false);

  async function save(event: SubmitEvent) {
    event.preventDefault();
    if (busy || mode === settings.lyrics.mode) return;
    busy = true;
    if (!(await saveSettings({ lyrics: { mode } }))) mode = settings.lyrics.mode;
    busy = false;
  }
</script>

<Section title={m.settings_lyrics_title()}>
  <p>{m.settings_lyrics_intro()}</p>
  <form onsubmit={save}>
    <div class="choices">
      <Select label={m.settings_lyrics_mode()} items={modes} bind:value={mode} />
    </div>
    <p>{m.settings_lyrics_notice()}</p>
    {#if configured}
      <dl>
        <dt>{m.lyrics_saved_to()}</dt>
        <dd>{destinationName('music', storage)}</dd>
      </dl>
      {#if storage === 'album'}<p>{m.settings_lyrics_album_notice()}</p>{/if}
      <!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- settingsHref resolves the section -->
      <a href={settingsHref('configuration') + '#storage'}>{m.lyrics_saved_change()}</a>
    {/if}
    <div><Button type="submit" variant="primary" disabled={busy}>{m.settings_save()}</Button></div>
  </form>
</Section>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  .choices {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-3);
  }

  .choices :global(.select) {
    max-width: 100%;
    white-space: normal;
    overflow-wrap: anywhere;
  }

  dl {
    margin: 0;
    display: flex;
    gap: 12px;
    flex-wrap: wrap;
  }
  dt {
    color: var(--text-muted);
    flex-basis: 14rem;
  }
  dd {
    margin: 0;
    font-weight: 600;
  }
  a {
    text-decoration: underline;
    text-underline-offset: 3px;
    font-weight: 600;
    color: var(--text);
    align-self: flex-start;
  }
  p {
    margin: 0;
    max-width: 80ch;
    color: var(--text-muted);
    overflow-wrap: anywhere;
  }
</style>
