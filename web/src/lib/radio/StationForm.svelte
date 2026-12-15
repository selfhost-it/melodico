<script lang="ts">
  import Button from '../components/Button.svelte';
  import TextField from '../components/TextField.svelte';
  import { m } from '../paraglide/messages';
  import { savePersonal, stationError } from './mine';

  /** Adds a personal station, or changes `station`: the server tries its stream first. */
  let {
    station,
    ondone
  }: {
    station?: { id: string; name: string; url?: string | null; homepage: string };
    ondone: () => void;
  } = $props();

  // svelte-ignore state_referenced_locally
  let name = $state(station?.name ?? '');
  // svelte-ignore state_referenced_locally
  let url = $state(station?.url ?? '');
  // svelte-ignore state_referenced_locally
  let homepage = $state(station?.homepage ?? '');
  let error = $state<string>();
  let saving = $state(false);

  async function save(event: SubmitEvent) {
    event.preventDefault();
    saving = true;
    error = undefined;
    try {
      await savePersonal(station?.id, {
        name: name.trim(),
        url: url.trim(),
        homepage: homepage.trim()
      });
      ondone();
    } catch (e) {
      error = stationError(e);
    } finally {
      saving = false;
    }
  }
</script>

<form
  class="form"
  onsubmit={save}
  aria-label={station ? m.radio_edit({ name: station.name }) : m.radio_add()}
>
  <TextField label={m.radio_field_name()} bind:value={name} required maxlength={200} />
  <TextField label={m.radio_field_url()} bind:value={url} type="url" required {error} />
  <TextField label={m.radio_field_homepage()} bind:value={homepage} type="url" />
  <div class="buttons">
    <Button variant="ghost" onclick={ondone}>{m.radio_cancel()}</Button>
    <Button variant="primary" type="submit" disabled={saving}>{m.radio_save()}</Button>
  </div>
</form>

<style>
  .form {
    display: grid;
    flex: 1;
    gap: var(--space-3);
    margin: var(--space-2) 0 var(--space-4);
  }

  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: var(--space-2);
  }
</style>
