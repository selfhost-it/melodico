<script lang="ts">
  import { untrack } from 'svelte';
  import Button from '../components/Button.svelte';
  import TextField from '../components/TextField.svelte';
  import { m } from '../paraglide/messages';
  import { saveSettings, type Settings } from './settings';

  /** The daily limits of the AI calls: per user and function, and for the whole server. */
  let { limits }: { limits: Settings['ai'] } = $props();

  const fields = [
    ['user_text', m.settings_ai_user_text],
    ['user_images', m.settings_ai_user_images],
    ['server_text', m.settings_ai_server_text],
    ['server_images', m.settings_ai_server_images]
  ] as const;
  let text = $state(
    untrack(() => Object.fromEntries(fields.map(([key]) => [key, String(limits[key])])))
  );
  let busy = $state(false);

  async function save(event: SubmitEvent) {
    event.preventDefault();
    const ai = Object.fromEntries(fields.map(([key]) => [key, Number(text[key])]));
    busy = true;
    await saveSettings({ ai: ai as Settings['ai'] });
    busy = false;
  }
</script>

<form onsubmit={save}>
  <h3>{m.settings_ai_limits()}</h3>
  <p class="muted">{m.settings_ai_limits_hint()}</p>
  {#each fields as [key, label] (key)}
    <TextField
      type="number"
      label={label()}
      bind:value={text[key]}
      min={0}
      max={100000}
      step={1}
      required
    />
  {/each}
  <div><Button type="submit" variant="primary" disabled={busy}>{m.save()}</Button></div>
</form>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
    padding-top: var(--space-4);
    border-top: 1px solid var(--white-07);
  }

  form > :global(.field) {
    max-width: 28rem;
  }

  h3,
  p {
    margin: 0;
  }

  /* A subheading: above the 14 px text and the 13 px labels of the fields. */
  h3 {
    font-size: var(--font-size-xl);
  }

  .muted {
    color: var(--text-muted);
  }
</style>
