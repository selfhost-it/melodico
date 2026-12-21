<script lang="ts">
  let { label, steps, current }: { label: string; steps: string[]; current: number } = $props();
</script>

<ol class="steps" aria-label={label}>
  {#each steps as name, i (name)}
    <li aria-current={i === current ? 'step' : undefined}>
      <span>{i + 1}</span>{name}
    </li>
  {/each}
</ol>

<style>
  .steps {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
    margin: -8px 0 0;
    padding: 0;
    list-style: none;
  }

  .steps li {
    display: flex;
    align-items: center;
    gap: 10px;
    color: var(--text-subtle);
    font-size: var(--font-size-md);
    font-weight: 600;
  }

  .steps li + li::before {
    content: '';
    width: 22px;
    height: 1px;
    background: var(--white-18);
  }

  .steps span {
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    box-sizing: border-box;
    border: 1px solid var(--white-18);
    border-radius: 50%;
    font-size: var(--font-size-xs);
    font-weight: 800;
  }

  .steps [aria-current] {
    color: var(--text);
  }

  .steps [aria-current] span {
    border-color: transparent;
    background: var(--accent);
    color: var(--on-accent);
  }
</style>
