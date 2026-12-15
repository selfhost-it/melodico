<script lang="ts">
  import Switch from '../components/Switch.svelte';
  import { m } from '../paraglide/messages';
  import Choice from '../profile/Choice.svelte';
  import { permissionLabels, qualityLabels } from './labels';
  import { permissions, qualities, withPermission, type Quality, type Rights } from './rights';

  /**
   * The switches of the permissions and the maximum quality of streaming. An admin has
   * every permission: the switches show it and do not move.
   */
  let { value, onchange }: { value: Rights; onchange: (rights: Rights) => void } = $props();

  const admin = $derived(value.role === 'admin');
  const quality = $derived(qualities.map((q) => ({ value: q, label: qualityLabels[q]() })));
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
<div class="quality">
  <Choice
    label={m.users_quality()}
    items={quality}
    value={value.max_quality}
    onchange={(max_quality: Quality) => onchange({ ...value, max_quality })}
  />
  <p>{m.users_quality_hint()}</p>
</div>

<style>
  .permissions {
    display: flex;
    flex-direction: column;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    border-top: 1px solid var(--white-06);
  }

  .quality {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding-top: var(--space-3);
    border-top: 1px solid var(--white-06);
  }

  p {
    margin: 0;
    color: var(--text-subtle);
    font-size: var(--font-size-sm);
  }
</style>
