<script lang="ts">
  import type { Snippet } from 'svelte';
  import Button from '../components/Button.svelte';
  import EmptyState from '../components/EmptyState.svelte';
  import type { IconName } from '../components/icons';
  import Skeleton from '../components/Skeleton.svelte';
  import { m } from '../paraglide/messages';

  /**
   * The common states of a page that loads data: an error with "Riprova", loading (a skeleton, or
   * the one given), empty (with an optional action), or the content.
   */
  let {
    loading = false,
    error = false,
    empty = false,
    onretry,
    emptyIcon = 'album',
    emptyTitle = '',
    emptyDescription,
    emptyAction,
    skeleton,
    children
  }: {
    loading?: boolean;
    error?: boolean;
    empty?: boolean;
    onretry: () => void;
    emptyIcon?: IconName;
    emptyTitle?: string;
    emptyDescription?: string;
    emptyAction?: Snippet;
    skeleton?: Snippet;
    children: Snippet;
  } = $props();
</script>

{#if error}
  <div role="alert">
    <EmptyState
      icon="alert"
      title={m.state_error_title()}
      description={m.state_error_description()}
    >
      {#snippet action()}
        <Button variant="primary" icon="refresh" onclick={onretry}>{m.state_retry()}</Button>
      {/snippet}
    </EmptyState>
  </div>
{:else if loading}
  <div class="loading" aria-busy="true">
    <span class="visually-hidden">{m.state_loading()}</span>
    {#if skeleton}
      {@render skeleton()}
    {:else}
      <Skeleton width="60%" height="1.25rem" />
      <Skeleton width="90%" />
      <Skeleton width="75%" />
    {/if}
  </div>
{:else if empty}
  <EmptyState
    icon={emptyIcon}
    title={emptyTitle}
    description={emptyDescription}
    action={emptyAction}
  />
{:else}
  {@render children()}
{/if}

<style>
  .loading {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }
</style>
