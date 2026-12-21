<script lang="ts">
  import { m } from '../paraglide/messages';
  const id = $props.id();
</script>

<div role="note" aria-labelledby={id}>
  <span aria-hidden="true">
    <svg
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      stroke-width="2"
      stroke-linecap="round"
      width="22"
      height="22"
    >
      <path d="M12 2v20M17 5H9a3.5 3.5 0 0 0 0 7h6a3.5 3.5 0 0 1 0 7H6" />
    </svg>
  </span>
  <div>
    <h3 {id}>{m.ai_cost_title()}</h3>
    <ul>
      <li>{m.ai_cost_calls()}</li>
      <li>{m.ai_cost_holder()}</li>
      <li>{m.ai_cost_liability()}</li>
    </ul>
    <p>{m.ai_cost_cap()}</p>
  </div>
</div>

<style>
  [role='note'] {
    display: flex;
    align-items: flex-start;
    gap: var(--space-4);
    padding: 18px var(--space-5);
    border-radius: 18px;
    background: color-mix(in srgb, var(--accent-orange) 10%, var(--surface-raised));
    border: 1px solid var(--danger-border);
  }
  span {
    display: grid;
    place-items: center;
    flex: none;
    width: 44px;
    height: 44px;
    border-radius: 50%;
    background: var(--accent-orange);
    color: var(--on-accent);
  }
  h3 {
    margin: 0;
    font: 700 1.125rem/1.4 var(--font-display);
    color: #ffd2c2;
  }
  ul {
    margin: var(--space-2) 0;
    padding-left: 18px;
    color: #f2e4de;
  }
  li + li {
    margin-top: var(--space-1);
  }
  p {
    margin: 0;
    color: #c9b5ae;
    font-size: var(--font-size-md);
  }
  @media (max-width: 520px) {
    [role='note'] {
      flex-direction: column;
    }
  }
</style>
