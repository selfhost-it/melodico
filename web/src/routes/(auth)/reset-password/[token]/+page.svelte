<script lang="ts">
  import { resolve } from '$app/paths';
  import { createQuery } from '@tanstack/svelte-query';
  import { api } from '../../../../lib/api';
  import Alert from '../../../../lib/auth/Alert.svelte';
  import { brokenLink, failureMessage } from '../../../../lib/auth/failures';
  import LinkProblem from '../../../../lib/auth/LinkProblem.svelte';
  import PasswordField from '../../../../lib/auth/PasswordField.svelte';
  import Button from '../../../../lib/components/Button.svelte';
  import { formatRelative } from '../../../../lib/i18n/format';
  import { m } from '../../../../lib/paraglide/messages';
  import Page from '../../../../lib/shell/Page.svelte';
  import type { PageProps } from './$types';

  /**
   * A link to choose a new password, in the style of the sign-in page. The server then ends
   * every session of the user, who signs in again with the new password.
   */
  let { params }: PageProps = $props();

  const link = createQuery(() => ({
    queryKey: ['password-reset', params.token],
    queryFn: async () =>
      (await api.GET('/api/password-reset/{token}', { params: { path: { token: params.token } } }))
        .data!,
    retry: false
  }));

  let password = $state('');
  let confirm = $state('');
  let checked = $state(false);
  let error = $state('');
  let broken: unknown = $state();
  let busy = $state(false);
  let done = $state(false);

  const missingPassword = $derived(checked && !password);
  const mismatch = $derived(checked && !!password && confirm !== password);

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (busy) return;
    checked = true;
    error = '';
    if (missingPassword || mismatch) return;
    busy = true;
    try {
      await api.POST('/api/password-reset/{token}', {
        params: { path: { token: params.token } },
        body: { password }
      });
      done = true;
    } catch (failure) {
      if (brokenLink(failure)) broken = failure;
      else error = failureMessage(failure);
    } finally {
      busy = false;
    }
  }
</script>

<Page title={m.page_reset_password()}>
  {#if done}
    <p class="auth-sub" role="status">{m.reset_done()}</p>
    <a class="btn btn-primary btn-lg" href={resolve('/(auth)/login')}>{m.link_to_login()}</a>
  {:else if broken || link.isError}
    <LinkProblem error={broken ?? link.error} />
  {:else if link.data}
    <p class="auth-sub">
      {m.reset_for({ username: link.data.username })}
      {m.link_expires({ when: formatRelative(new Date(link.data.expires_at * 1000)) })}
    </p>
    <form class="auth-form" novalidate onsubmit={submit}>
      {#if error}<Alert message={error} />{/if}
      <PasswordField
        label={m.login_password()}
        bind:value={password}
        autocomplete="new-password"
        size="lg"
        hint={m.password_rules()}
        error={missingPassword ? m.login_password_missing() : undefined}
      />
      <PasswordField
        label={m.password_confirm()}
        bind:value={confirm}
        autocomplete="new-password"
        size="lg"
        error={mismatch ? m.password_mismatch() : undefined}
      />
      <Button
        type="submit"
        variant="primary"
        size="lg"
        class="auth-submit"
        aria-disabled={busy}
        aria-busy={busy}
      >
        {busy ? m.auth_busy() : m.reset_submit()}
      </Button>
    </form>
  {/if}
</Page>
