<script lang="ts">
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { tick } from 'svelte';
  import { api, ApiError, keys, queryClient } from '../../../lib/api';
  import Alert from '../../../lib/auth/Alert.svelte';
  import { failureMessage } from '../../../lib/auth/failures';
  import Wall from '../../../lib/auth/Wall.svelte';
  import Icon from '../../../lib/components/Icon.svelte';
  import type { components } from '../../../lib/api/schema';
  import { m } from '../../../lib/paraglide/messages';
  import Admin from '../../../lib/setup/Admin.svelte';
  import Finish from '../../../lib/setup/Finish.svelte';
  import Folders from '../../../lib/setup/Folders.svelte';
  import { requirements, type NewAdmin } from '../../../lib/setup/requirements';
  import Steps from '../../../lib/setup/Steps.svelte';
  import Welcome from '../../../lib/setup/Welcome.svelte';
  import Logo from '../../../lib/shell/Logo.svelte';
  import { serverQuery } from '../../../lib/shell/session';

  /**
   * The setup of the first start: welcome with the setup code of the log,
   * the folders of the configuration, the first admin, then the first scan. Only while the server
   * waits for it (`needs_setup`): else the sign-in page opens. Its own frame, without the halves of
   * the other sign-in pages.
   */
  const server = serverQuery();
  const toLogin = () => goto(resolve('/(auth)/login'), { replaceState: true });

  let step = $state(1);
  let code = $state('');
  // The code the server took last: refused later, it changed with a restart.
  let checked = '';
  let codeMissing = $state(false);
  let folders = $state<components['schemas']['SetupFolders']>({});
  let admin = $state<NewAdmin>({ username: '', email: '', password: '', confirm: '' });
  let emailSaved = $state(false);
  // Once the admin exists the setup stays at step 4, and needs_setup turns false.
  let created = $state(false);
  // A function, so that the message follows a change of the language.
  let error = $state<(() => string) | null>(null);
  let busy = $state(false);

  $effect(() => {
    if (server.data && !server.data.needs_setup && !created) void toLogin();
  });

  // The host the server is reached at, as in the design: without the scheme.
  const address = $derived(server.data?.public_url?.replace(/^\w+:\/\/|\/$/g, '') || location.host);
  const adminReady = $derived(requirements(admin).every((r) => r.met));
  // An empty folder only warns: the share may be mounted later, and the scan waits for it.
  const usable = (folder?: { state: string } | null) =>
    folder?.state === 'readable' || folder?.state === 'empty';
  // The music is needed; the audiobooks only if configured.
  const foldersReady = $derived(
    usable(folders.music_dir) && (!folders.audiobooks_dir || usable(folders.audiobooks_dir))
  );
  const ready = $derived(step === 2 ? foldersReady : step === 3 ? adminReady : true);
  const hints: Record<number, () => string> = {
    2: () => (folders.music_dir ? m.setup_fix_folders() : m.setup_need_music()),
    3: m.setup_req_missing
  };
  const hint = $derived(ready ? '' : hints[step]());
  const labels = [m.setup_start, m.setup_continue, m.setup_create, m.setup_open_library];
  const label = $derived(labels[step - 1]());

  function go(n: number) {
    step = n;
    void tick().then(() => document.querySelector<HTMLElement>('h1.page-title')?.focus());
  }

  async function submit(event: SubmitEvent) {
    event.preventDefault();
    if (busy || !ready) return;
    if (step === 4) return openLibrary();
    error = null;
    if (step === 2) return go(3);
    if (step === 3) return run(create);
    codeMissing = !code.trim();
    if (!codeMissing) await run(check);
  }

  async function run(action: () => Promise<void>) {
    busy = true;
    try {
      await action();
    } catch (failure) {
      await failed(failure);
    } finally {
      busy = false;
    }
  }

  async function check() {
    const answer = await api.POST('/api/setup/check', { body: { code } });
    folders = answer.data ?? {};
    checked = code;
    go(2);
  }

  async function create() {
    const username = admin.username.trim();
    await api.POST('/api/setup', { body: { code, username, password: admin.password } });
    created = true;
    const email = admin.email.trim();
    if (email) {
      // The admin exists already: a failure here only leaves the email to the profile.
      emailSaved = await api
        .PUT('/api/me/profile', { body: { display_name: username, email } })
        .then(() => true)
        .catch(() => false);
      if (!emailSaved) error = m.setup_email_failed;
    }
    go(4);
  }

  async function openLibrary() {
    queryClient.clear();
    await goto(resolve('/(app)'), { replaceState: true });
  }

  async function failed(failure: unknown) {
    if (!(failure instanceof ApiError)) return void (error = () => failureMessage(failure));
    // Someone else was first: the admin exists, and signs in. The cached info still says
    // needs_setup, and the sign-in page would send the user back here.
    if (failure.code === 'setup_done') {
      await queryClient.invalidateQueries({ queryKey: keys.server });
      return void toLogin();
    }
    // A code the server took and refuses now: the server restarted with a new one. Step 2 asks for
    // that restart when a folder is wrong, and the user comes back to step 1 with the old code.
    if (failure.code === 'invalid_setup_code' && (step !== 1 || code === checked)) {
      error = m.setup_code_changed;
      code = '';
      return go(1);
    }
    error = () => failureMessage(failure);
  }
</script>

<svelte:head><title>{m.page_title({ page: m.page_setup() })}</title></svelte:head>

<div class="setup">
  <Wall backdrop />
  <header>
    <span class="logo"><Logo /></span>
    <p>{m.setup_header({ address })}</p>
  </header>
  {#if server.data?.needs_setup || created}
    <Steps {step} locked={created} {go} />
    <main id="main">
      <form novalidate onsubmit={submit}>
        <div class="content" class:centered={step === 1 || step === 4}>
          {#if error}<Alert message={error()} />{/if}
          {#if step === 1}
            <Welcome
              bind:code
              error={codeMissing ? m.setup_code_missing() : undefined}
              {address}
              version={server.data?.version}
            />
          {:else if step === 2}
            <Folders
              {code}
              music={folders.music_dir}
              audiobooks={folders.audiobooks_dir}
              onrefused={failed}
            />
          {:else if step === 3}
            <Admin bind:admin />
          {:else}
            <Finish
              music={folders.music_dir}
              audiobooks={folders.audiobooks_dir}
              username={admin.username.trim()}
              email={emailSaved ? admin.email.trim() : ''}
            />
          {/if}
        </div>
        <footer>
          <div>
            {#if step > 1 && !created}
              <button type="button" class="back" onclick={() => go(step - 1)}>
                <Icon name="chevron-left" size={18} />{m.setup_back()}
              </button>
            {/if}
          </div>
          <div class="next">
            {#if hint}<span class="hint">{hint}</span>{/if}
            <button type="submit" class="primary" aria-disabled={busy || !ready}>
              {busy ? m.auth_busy() : label}<Icon name="chevron-right" size={18} />
            </button>
          </div>
        </footer>
      </form>
    </main>
  {:else if server.isError}
    <main id="main" class="lost"><Alert message={failureMessage(server.error)} /></main>
  {/if}
</div>

<style>
  .setup {
    position: relative;
    display: flex;
    flex-direction: column;
    min-height: 100vh;
  }

  .setup > :global(:not(.wall)) {
    position: relative;
  }

  header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 12px 24px;
    padding: 28px 48px 0;
  }

  .logo {
    color: var(--accent);
  }

  header p {
    margin: 0;
    color: var(--text-subtle);
    font-size: var(--font-size-md);
  }

  main {
    display: flex;
    flex: 1;
    box-sizing: border-box;
    justify-content: center;
    padding: 40px 48px;
  }

  form {
    display: flex;
    flex-direction: column;
    gap: 32px;
    width: 100%;
    max-width: 940px;
  }

  .content {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 24px;
  }

  .content.centered {
    justify-content: center;
  }

  footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding-top: 24px;
    border-top: 1px solid var(--white-08);
  }

  .next {
    display: flex;
    align-items: center;
    gap: 16px;
  }

  .hint {
    color: var(--text-muted);
    font-size: var(--font-size-md);
  }

  footer button {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    height: 52px;
    border-radius: var(--radius-full);
    font: inherit;
    font-size: var(--font-size-lg);
    font-weight: 600;
    cursor: pointer;
  }

  .back {
    padding: 0 22px 0 16px;
    border: 1px solid var(--white-18);
    background: transparent;
    color: var(--text);
  }

  .back:hover {
    border-color: var(--white-40);
    background: var(--white-04);
  }

  .primary {
    gap: 10px;
    padding: 0 26px;
    border: 0;
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 700;
  }

  .primary[aria-disabled='true'] {
    opacity: 0.4;
    cursor: not-allowed;
  }

  .lost {
    align-items: flex-start;
  }

  @media (max-width: 700px) {
    header,
    main {
      padding-right: 20px;
      padding-left: 20px;
    }

    footer {
      align-items: flex-end;
    }

    .next {
      flex-direction: column;
      align-items: flex-end;
      gap: 8px;
      text-align: right;
    }
  }

  @media (max-width: 375px) {
    .back,
    .primary {
      padding-inline: 14px;
    }
  }
</style>
