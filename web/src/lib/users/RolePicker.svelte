<script lang="ts">
  import { m } from '../paraglide/messages';
  import { roleDescriptions, roleLabels } from './labels';
  import { roles, type Role } from './rights';

  let {
    value,
    locked,
    onchange
  }: { value: Role; locked: boolean; onchange: (role: Role) => void } = $props();
  const id = $props.id();
</script>

<h3 {id}>{m.users_role()}</h3>
<fieldset disabled={locked} aria-labelledby={id} aria-describedby="{id}-note">
  {#each roles as role (role)}
    <label class:on={value === role}>
      <input
        class="visually-hidden"
        type="radio"
        name={id}
        value={role}
        checked={value === role}
        onchange={() => onchange(role)}
      />
      {roleLabels[role]()}
    </label>
  {/each}
</fieldset>
<p id="{id}-note">{locked ? m.users_role_self() : roleDescriptions[value]()}</p>

<style>
  fieldset {
    display: flex;
    flex-wrap: wrap;
    gap: 2px;
    width: fit-content;
    min-width: 0;
    padding: 3px;
    margin: 10px 0;
    border: 1px solid var(--white-12);
    border-radius: var(--radius-full);
  }
  label {
    display: flex;
    align-items: center;
    padding: 0 14px;
    min-height: 36px;
    font-size: var(--font-size-md);
    font-weight: 600;
    color: var(--text-3);
    border-radius: var(--radius-full);
    cursor: pointer;
  }
  .on {
    background: var(--text);
    color: var(--bg);
  }
  fieldset:disabled label {
    opacity: 0.5;
    cursor: not-allowed;
  }
  label:has(input:focus-visible) {
    outline: 2px solid var(--focus);
    outline-offset: 2px;
  }
  p {
    margin: 0;
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }
  @media (max-width: 520px) {
    label {
      padding: 0 7px;
    }
  }
</style>
