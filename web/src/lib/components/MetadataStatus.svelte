<script lang="ts">
  import Icon from './Icon.svelte';

  // Omit role inside the live region that also announces progress and errors.
  let { message, hint, role }: { message: string; hint?: string; role?: 'status' } = $props();
</script>

{#if hint}
  <div class="empty" {role}>
    <Icon name="search" size={22} />
    <p class="strong">{message}</p>
    <p>{hint}</p>
  </div>
{:else}
  <p class="count" {role}>{message}</p>
{/if}

<style>
  p {
    margin: 0;
  }

  .count[role='status'] {
    overflow-wrap: anywhere;
  }

  .count {
    color: var(--text-muted);
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: 0.14em;
    text-transform: uppercase;
  }

  .strong {
    color: var(--text);
    font-size: var(--font-size-base);
    font-weight: 600;
  }

  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--space-2);
    padding: 40px 20px;
    border: 1px dashed var(--white-16);
    border-radius: 16px;
    color: var(--text-muted);
    font-size: var(--font-size-md);
    text-align: center;
  }
</style>
