<script lang="ts">
  import { untrack } from 'svelte';
  import { api, ApiError, keys, queryClient } from '../api';
  import Button from '../components/Button.svelte';
  import TextField from '../components/TextField.svelte';
  import { toast } from '../components/toast.svelte';
  import { m } from '../paraglide/messages';
  import type { Me } from '../shell/session';
  import Password from './Password.svelte';
  import Section from './Section.svelte';

  /**
   * The account: the username, the display name and, for a user with a password of melodico, its
   * change. The identity provider manages the name of a user of OIDC.
   */
  let { me }: { me: Me } = $props();

  let name = $state(untrack(() => me.display_name));
  let nameError = $state<string>();
  let busy = $state(false);

  async function saveName(event: SubmitEvent) {
    event.preventDefault();
    nameError = undefined;
    busy = true;
    try {
      const answer = await api.PUT('/api/me/profile', {
        body: { display_name: name, email: me.email }
      });
      if (answer.data) queryClient.setQueryData(keys.me, answer.data);
      toast(m.profile_saved());
    } catch (error) {
      if (error instanceof ApiError && error.status === 422)
        nameError = m.profile_display_name_invalid();
      // A 403 has its toast already (api/errors.ts).
      else if (!(error instanceof ApiError && error.status === 403)) toast(m.save_failed());
    } finally {
      busy = false;
    }
  }
</script>

<Section title={m.profile_account()}>
  <dl>
    <dt>{m.profile_username()}</dt>
    <dd>{me.username}</dd>
  </dl>
  <form class="row" onsubmit={saveName}>
    <TextField
      label={m.profile_display_name()}
      bind:value={name}
      required
      maxlength={100}
      autocomplete="name"
      disabled={me.oidc}
      hint={me.oidc ? m.api_forbidden_oidc() : undefined}
      error={nameError}
    />
    {#if !me.oidc}
      <Button type="submit" disabled={busy}>{m.save()}</Button>
    {/if}
  </form>
  {#if me.local_password}
    <Password username={me.username} />
  {/if}
</Section>

<style>
  dl {
    display: flex;
    gap: var(--space-2);
    margin: 0;
  }

  dt {
    color: var(--text-muted);
  }

  dd {
    margin: 0;
    font-weight: 600;
  }

  .row {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    gap: var(--space-3);
  }

  .row > :global(.field) {
    flex: 1;
    min-width: 16rem;
  }

  .row > :global(.btn) {
    margin-top: 1.75rem;
  }
</style>
