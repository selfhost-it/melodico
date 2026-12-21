<script lang="ts">
  import Switch from '../components/Switch.svelte';
  import { permissionLabels } from './labels';
  import { permissions, withPermission, type Rights } from './rights';

  /** Admins have all six permissions. Their switches stay on. */
  let { value, onchange }: { value: Rights; onchange: (rights: Rights) => void } = $props();

  const admin = $derived(value.role === 'admin');
</script>

<ul class="permissions">
  {#each permissions as permission (permission)}
    {@const [label, description] = permissionLabels[permission]}
    <li>
      <Switch
        label={label()}
        description={description()}
        disabled={admin}
        bind:checked={
          () => admin || value.permissions.includes(permission),
          (on) => onchange(withPermission(value, permission, on))
        }
      />
    </li>
  {/each}
</ul>

<style>
  ul {
    margin: 6px 0 0;
    padding: 0;
    list-style: none;
  }
  li :global(.switch:disabled) {
    opacity: 0.45;
    cursor: not-allowed;
  }
</style>
