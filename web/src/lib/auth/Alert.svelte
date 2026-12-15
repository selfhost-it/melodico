<script lang="ts">
  import Icon from '../components/Icon.svelte';

  /** The error of a form of the sign-in pages: read out as soon as it shows. */
  let { message }: { message: string } = $props();
</script>

<div class="alert" role="alert">
  <Icon name="alert" size={18} />
  <span>{message}</span>
</div>

<style>
  .alert {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 12px 14px;
    border: 1px solid var(--danger-border);
    border-radius: var(--radius-xl);
    background: var(--danger-bg);
    color: var(--danger-text);
  }

  .alert :global(svg) {
    flex: none;
    margin-top: 1px;
  }
</style>
