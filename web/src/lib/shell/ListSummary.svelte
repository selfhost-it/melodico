<script lang="ts">
  let {
    label,
    facts,
    inline = false
  }: { label?: string; inline?: boolean; facts: [label: string, value: string][] } = $props();
</script>

<dl class:summary={inline} aria-label={label}>
  {#each facts as [name, value] (name)}
    <div>
      <dt>{name}</dt>
      <dd class="num">{value}</dd>
    </div>
  {/each}
</dl>

<style>
  dl:not(.summary) {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(160px, 100%), 1fr));
    column-gap: 24px;
    margin: 0;
    border-top: 1px solid var(--white-14);
  }

  dl:not(.summary) div {
    padding: 16px 0 18px;
    border-bottom: 1px solid var(--white-08);
  }

  dt {
    color: var(--text-subtle);
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: var(--tracking-label);
    text-transform: uppercase;
  }

  dl:not(.summary) dd {
    margin: 6px 0 0;
    font-family: var(--font-display);
    font-size: var(--font-size-stat);
    font-weight: 700;
    line-height: 1;
    letter-spacing: var(--tracking-display);
  }

  .summary {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-3) var(--space-8);
    margin: 0 0 var(--space-5);
  }

  .summary dt {
    color: var(--text-muted);
  }

  .summary dd {
    margin: 2px 0 0;
    font-size: var(--font-size-xl);
    font-weight: 600;
  }
</style>
