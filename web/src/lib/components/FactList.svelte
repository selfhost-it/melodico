<script lang="ts">
  import { m } from '../paraglide/messages';
  let { id, facts }: { id: string; facts: [string, string | number | null | undefined][] } =
    $props();
</script>

<section aria-labelledby={id}>
  <h2 {id}>{m.album_details()}</h2>
  <dl>
    {#each facts as [label, value] (label)}
      {#if value != null && value !== ''}
        <div>
          <dt>{label}</dt>
          <dd>{value}</dd>
        </div>
      {/if}
    {/each}
  </dl>
</section>

<style>
  section {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  h2 {
    margin: 0;
    font-family: var(--font-display);
    font-size: 1.375rem;
    line-height: 1;
    font-weight: 700;
    letter-spacing: var(--tracking-display);
  }

  dl {
    margin: 0;
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(220px, 100%), 1fr));
    column-gap: var(--space-6);
    border-top: 1px solid var(--white-14);
  }

  dl > div {
    min-width: 0;
    padding: 14px 0;
    border-bottom: 1px solid var(--white-08);
  }

  dt {
    font-size: var(--font-size-xs);
    font-weight: 600;
    letter-spacing: var(--tracking-label);
    text-transform: uppercase;
    color: var(--text-subtle);
  }

  dd {
    margin: 6px 0 0;
    font-weight: 500;
    overflow-wrap: anywhere;
  }
</style>
