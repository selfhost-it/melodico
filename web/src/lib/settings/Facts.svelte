<script lang="ts">
  /** Values to read, not to change: those of the configuration and the state of the server. */
  let { items }: { items: { label: string; value: string; note?: string }[] } = $props();
</script>

<dl>
  {#each items as item (item.label)}
    <div>
      <dt>{item.label}</dt>
      <dd>
        <span class="value">{item.value}</span>
        {#if item.note}<span class="note">{item.note}</span>{/if}
      </dd>
    </div>
  {/each}
</dl>

<style>
  dl {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
    margin: 0;
  }

  div {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1) var(--space-4);
  }

  dt {
    flex: 0 0 14rem;
    color: var(--text-muted);
  }

  dd {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    min-width: 0;
    margin: 0;
  }

  .value {
    font-weight: 600;
    overflow-wrap: anywhere;
  }

  .note {
    color: var(--text-muted);
  }
</style>
