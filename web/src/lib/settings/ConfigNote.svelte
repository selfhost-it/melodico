<script lang="ts">
  import { m } from '../paraglide/messages';

  /** Why the values above cannot change here: they come from melodico.toml (docs/settings.md). */
</script>

<p>{m.settings_from_config()}</p>

<style>
  p {
    margin: 0;
    color: var(--text-muted);
    font-size: var(--font-size-sm);
  }
</style>
