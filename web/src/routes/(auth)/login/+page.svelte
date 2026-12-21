<script lang="ts">
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { page } from '$app/state';
  import { tick } from 'svelte';
  import { api, ApiError, queryClient } from '../../../lib/api';
  import type { components } from '../../../lib/api/schema';
  import Alert from '../../../lib/auth/Alert.svelte';
  import {
    codeMessage,
    failureMessage,
    loadRetryAt,
    nextPage,
    saveRetryAt,
    tooMany,
    waitLabel,
    waitOf
  } from '../../../lib/auth/failures';
  import PasswordField from '../../../lib/auth/PasswordField.svelte';
  import Button from '../../../lib/components/Button.svelte';
  import Icon from '../../../lib/components/Icon.svelte';
  import TextField from '../../../lib/components/TextField.svelte';
  import { m } from '../../../lib/paraglide/messages';
  import Page from '../../../lib/shell/Page.svelte';
  import { serverQuery } from '../../../lib/shell/session';

  const server = serverQuery();
  // Keep the provider and version visible while the successful sign-in clears the query cache.
  let info = $state<components['schemas']['ServerInfo']>();
  $effect(() => {
    if (server.data) info = server.data;
  });
  const oidc = $derived(info?.oidc?.display_name);

  // A server without its first admin has nobody to sign in: the setup comes first.
  $effect(() => {
    if (server.data?.needs_setup) void goto(resolve('/(auth)/setup'), { replaceState: true });
  });

  let username = $state('');
  let password = $state('');
  let remember = $state(true);
  let missing = $state({ username: false, password: false });
  // After a 429: when a new attempt may start, and the seconds left until then. A reload keeps it.
  const retryAt = loadRetryAt();
  const left = Math.max(0, Math.ceil((retryAt - Date.now()) / 1000));
  let until = $state(retryAt);
  let now = $state(Date.now());
  const wait = $derived(Math.max(0, Math.ceil((until - now) / 1000)));
  // The identity provider sends the browser back here with the reason of a failure.
  const oidcError = page.url.searchParams.get('oidc_error');
  let error = $state(oidcError ? codeMessage(oidcError) : left > 0 ? tooMany(left) : '');
  let wrong = $state(false);
  let busy = $state(false);
  let hello = $state('');

  $effect(() => {
    if (until <= Date.now()) return;
    const timer = setInterval(() => {
      now = Date.now();
      if (now >= until) clearInterval(timer);
    }, 250);
    return () => clearInterval(timer);
  });

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (busy || wait > 0) return;
    missing = { username: !username.trim(), password: !password };
    if (missing.username || missing.password) {
      error = '';
      return;
    }
    busy = true;
    error = '';
    wrong = false;
    try {
      const answer = await api.POST('/api/auth/login', { body: { username, password, remember } });
      hello = answer.data?.display_name || username.trim();
      saveRetryAt(0);
      // The pages read the signed-in user again, and nothing of the time before.
      queryClient.clear();
      await tick();
      // A path of this site only (nextPage), which resolve() cannot type.
      // eslint-disable-next-line svelte/no-navigation-without-resolve
      await goto(nextPage(page.url.searchParams.get('next')), { replaceState: true });
    } catch (failure) {
      hello = '';
      password = '';
      error = failureMessage(failure);
      wrong = failure instanceof ApiError && failure.code === 'invalid_credentials';
      now = Date.now();
      until = now + waitOf(failure) * 1000;
      saveRetryAt(until);
    } finally {
      busy = false;
    }
  }

  function withProvider() {
    // The server checks `next` again before it sends the browser there.
    const next = nextPage(page.url.searchParams.get('next'));
    location.assign(
      `/api/auth/oidc/start?${new URLSearchParams({ remember: `${remember}`, next })}`
    );
  }
</script>

<Page title={m.page_login()} heading={hello ? m.login_hello({ name: hello }) : undefined}>
  <p class="auth-sub" aria-live="polite">
    {hello ? m.login_opening() : m.login_subtitle({ server: location.host })}
  </p>
  <form class="auth-form" novalidate onsubmit={submit}>
    {#if error}<Alert message={error} />{/if}
    <TextField
      label={m.login_username()}
      size="lg"
      bind:value={username}
      autocomplete="username"
      autocapitalize="none"
      spellcheck="false"
      error={missing.username ? m.login_username_missing() : undefined}
      oninput={() => (missing.username = false)}
    />
    <PasswordField
      label={m.login_password()}
      size="lg"
      bind:value={password}
      autocomplete="current-password"
      error={missing.password ? m.login_password_missing() : undefined}
      invalid={wrong}
    />
    <label class="remember">
      <span class="box">
        <input type="checkbox" bind:checked={remember} />
        {#if remember}<Icon name="check" size={13} />{/if}
      </span>
      {m.login_remember()}
    </label>
    <Button
      type="submit"
      variant="primary"
      size="lg"
      class="auth-submit"
      aria-disabled={busy || wait > 0}
      aria-busy={busy}
    >
      {#if busy}<span class="spinner" aria-hidden="true"></span>{/if}
      {busy ? m.login_busy() : wait > 0 ? waitLabel(wait) : m.login_submit()}
    </Button>
  </form>
  {#if oidc}
    <div class="or"><span></span>{m.login_or()}<span></span></div>
    <Button
      variant="secondary"
      size="lg"
      icon="key"
      class="auth-submit auth-sso"
      onclick={withProvider}
    >
      <span>{m.login_sso({ name: oidc })}</span>
    </Button>
  {/if}
  <div class="auth-foot foot">
    <p>{m.login_forgot()}</p>
    {#if info}<p class="version">{m.login_version({ version: info.version })}</p>{/if}
  </div>
</Page>

<style>
  .remember {
    display: flex;
    align-self: flex-start;
    align-items: center;
    gap: 10px;
    min-height: var(--control-height);
    color: var(--text-3);
    font-size: var(--font-size-base);
    cursor: pointer;
  }

  .box {
    position: relative;
    display: grid;
    place-items: center;
    flex: none;
    width: 20px;
    height: 20px;
  }

  .box input {
    appearance: none;
    box-sizing: border-box;
    width: 20px;
    height: 20px;
    margin: 0;
    border: 1.5px solid var(--white-40);
    border-radius: var(--radius-sm);
    background: transparent;
    cursor: pointer;
  }

  .box input:checked {
    border-color: var(--accent);
    background: var(--accent);
  }

  .box :global(svg) {
    position: absolute;
    color: var(--on-accent);
    stroke-width: 3;
    pointer-events: none;
  }

  :global(.auth-sso.btn-secondary) {
    gap: 10px;
    padding-block: 8px;
    border-color: var(--white-18);
    background: transparent;
    white-space: normal;
    overflow-wrap: anywhere;
  }

  :global(.auth-sso.btn-secondary:hover:not(:disabled)) {
    border-color: rgba(255, 255, 255, 0.45);
    background: var(--white-04);
  }

  :global(.auth-sso.btn-secondary svg) {
    flex: none;
  }

  .spinner {
    width: 18px;
    height: 18px;
    box-sizing: border-box;
    border: 2.5px solid rgba(11, 11, 15, 0.25);
    border-top-color: var(--on-accent);
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  .or {
    display: flex;
    align-items: center;
    gap: 12px;
    color: var(--text-subtle);
    font-size: var(--font-size-sm);
  }

  .or span {
    flex: 1;
    height: 1px;
    background: rgba(255, 255, 255, 0.1);
  }

  .foot {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding-top: 4px;
  }

  .foot p {
    margin: 0;
  }

  .version {
    white-space: nowrap;
  }
</style>
