<script lang="ts">
  import { logoOf } from './catalog';

  /** The logo of a station; the server draws its initials when it has none (docs/radio.md, "Logos"). */
  let { id, size = 44 }: { id: string; size?: number } = $props();
</script>

<img class="art" src={logoOf(id)} alt="" width={size} height={size} loading="lazy" />

<style>
  .art {
    flex: none;
    border-radius: var(--radius-md);
    background: var(--white-08);
    object-fit: cover;
  }
</style>
