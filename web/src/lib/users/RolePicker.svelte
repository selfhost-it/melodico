<script lang="ts">
  import { m } from '../paraglide/messages';
  import { roleDescriptions, roleLabels } from './labels';
  import { roles, type Role } from './rights';

  /**
   * The role as three cards with their descriptions, on radio buttons: the arrows move
   * between them. `locked` for the admin's own account, which keeps its role.
   */
  let {
    value,
    locked = false,
    onchange
  }: { value: Role; locked?: boolean; onchange: (role: Role) => void } = $props();

  const id = $props.id();
</script>

<fieldset class="roles" aria-describedby={locked ? `${id}-locked` : undefined}>
  <legend class="visually-hidden">{m.users_role()}</legend>
  {#each roles as role (role)}
    <label class="card" class:on={value === role} class:locked>
      <input
        class="visually-hidden"
        type="radio"
        name={id}
        value={role}
        checked={value === role}
        disabled={locked && value !== role}
        onchange={() => !locked && onchange(role)}
      />
      <span class="title">
        {roleLabels[role]()}
        <span class="dot" aria-hidden="true"></span>
      </span>
      <span class="description">{roleDescriptions[role]()}</span>
    </label>
  {/each}
</fieldset>
{#if locked}<p id="{id}-locked" class="note">{m.users_role_self()}</p>{/if}

<style>
  .roles {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(10rem, 1fr));
    gap: var(--space-2);
    margin: 0;
    padding: 0;
    border: 0;
  }

  .card {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 14px;
    border: 1px solid var(--white-12);
    border-radius: var(--radius-2xl);
    cursor: pointer;
  }

  .card:has(input:focus-visible) {
    outline: 2px solid var(--focus);
    outline-offset: 2px;
  }

  .card.on {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 9%, var(--surface-menu));
  }

  .card.locked {
    cursor: not-allowed;
  }

  .card.locked:not(.on) {
    opacity: 0.45;
  }

  .title {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-2);
    font-weight: 700;
  }

  .dot {
    display: grid;
    place-items: center;
    box-sizing: border-box;
    width: 18px;
    height: 18px;
    border: 2px solid var(--white-12);
    border-radius: 50%;
  }

  .on .dot {
    border-color: var(--accent);
  }

  .on .dot::after {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--accent);
    content: '';
  }

  .description,
  .note {
    color: var(--text-muted);
    font-size: var(--font-size-sm);
    line-height: 1.4;
  }

  .note {
    margin: 0;
    color: var(--text-subtle);
  }
</style>
