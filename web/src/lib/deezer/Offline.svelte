<script lang="ts">
  import Button from '../components/Button.svelte';
  import Icon from '../components/Icon.svelte';
  import { m } from '../paraglide/messages';

  /** "Deezer non risponde", with "Riprova" (`onretry`). */
  let { onretry }: { onretry: () => void } = $props();
</script>

<div class="offline" role="alert">
  <Icon name="alert" size={22} />
  <div>
    <p class="strong">{m.deezer_offline()}</p>
    <p>{m.deezer_offline_hint()}</p>
  </div>
  <Button onclick={onretry}>{m.state_retry()}</Button>
</div>

<style>
  p {
    margin: 0;
  }

  .strong {
    color: var(--text);
    font-size: var(--font-size-base);
    font-weight: 600;
  }

  .offline {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 18px;
    border: 1px solid rgba(242, 193, 78, 0.35);
    border-radius: 16px;
    background: rgba(242, 193, 78, 0.08);
    color: var(--text-2);
    font-size: var(--font-size-md);
  }

  .offline > :global(svg) {
    flex: none;
    color: #f2c14e;
  }

  .offline div {
    flex: 1;
    min-width: 0;
  }
</style>
