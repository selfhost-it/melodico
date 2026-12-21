<script lang="ts">
  let { label, stats }: { label: string; stats: { label: string; value: string }[] } = $props();
</script>

<section aria-label={label}>
  <dl>
    {#each stats as stat (stat.label)}
      <div>
        <dt>{stat.label}</dt>
        <dd>{stat.value}</dd>
      </div>
    {/each}
  </dl>
</section>

<style>
  dl {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(180px, 100%), 1fr));
    gap: var(--space-4);
    margin: 0;
  }

  dl div {
    min-width: 0;
    padding: var(--space-4) var(--space-5);
    border: 1px solid var(--white-06);
    border-radius: var(--radius-2xl);
    background: var(--white-04);
  }

  dt {
    color: var(--text-muted);
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: var(--tracking-label);
    text-transform: uppercase;
  }

  dd {
    margin: var(--space-1) 0 0;
    overflow: hidden;
    font-size: var(--font-size-xl);
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
