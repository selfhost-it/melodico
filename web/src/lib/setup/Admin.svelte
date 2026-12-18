<script lang="ts">
  import PasswordField from '../auth/PasswordField.svelte';
  import Icon from '../components/Icon.svelte';
  import TextField from '../components/TextField.svelte';
  import { m } from '../paraglide/messages';
  import { requirements, type NewAdmin, type Requirement } from './requirements';

  /**
   * Step 3 of the setup: the first admin, with the list of the rules of the server ticked
   * as they are met; beside it what comes later, other users and Authentik.
   */
  let { admin = $bindable() }: { admin: NewAdmin } = $props();

  const labels: Record<Requirement, () => string> = {
    username: m.setup_req_username,
    email: m.setup_req_email,
    password: m.setup_req_password,
    match: m.setup_req_match
  };
  const list = $derived(requirements(admin));
  // The same word in every language.
  const sso = 'SSO';
</script>

<div class="admin">
  <div class="head">
    <h1 class="page-title" tabindex="-1">{m.setup_admin_title()}</h1>
    <p>{m.setup_admin_intro()}</p>
  </div>
  <div class="columns">
    <div class="fields">
      <TextField
        label={m.login_username()}
        bind:value={admin.username}
        autocomplete="username"
        autocapitalize="none"
        spellcheck="false"
      />
      <TextField
        label={m.setup_email()}
        bind:value={admin.email}
        type="email"
        autocomplete="email"
        spellcheck="false"
        hint={m.setup_email_hint()}
      />
      <PasswordField
        label={m.login_password()}
        bind:value={admin.password}
        autocomplete="new-password"
      />
      <PasswordField
        label={m.setup_password_again()}
        bind:value={admin.confirm}
        autocomplete="new-password"
      />
      <ul aria-label={m.setup_requirements()}>
        {#each list as { key, met } (key)}
          <li class:met>
            <span class="tick" aria-hidden="true"><Icon name="check" size={11} /></span>
            {labels[key]()}
            <span class="visually-hidden">{met ? m.setup_req_met() : m.setup_req_unmet()}</span>
          </li>
        {/each}
      </ul>
    </div>
    <div class="notes">
      <section>
        <span class="icon"><Icon name="users" size={20} /></span>
        <div>
          <h2>{m.setup_others_title()}</h2>
          <p>{m.setup_others()}</p>
        </div>
      </section>
      <section>
        <span class="icon"><Icon name="key" size={20} /></span>
        <div>
          <h2>{m.setup_sso_title()}<span class="badge">{sso}</span></h2>
          <p>{m.setup_sso()}</p>
        </div>
      </section>
    </div>
  </div>
</div>

<style>
  .admin {
    display: flex;
    flex-direction: column;
    gap: 26px;
  }

  .head {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    text-align: center;
  }

  h1 {
    margin: 0;
    font-family: var(--font-display);
    font-size: clamp(2rem, 12vw, 3rem);
    line-height: 1;
    letter-spacing: -0.03em;
  }

  .head p {
    margin: 0;
    color: var(--text-3);
    font-size: 1rem;
  }

  .columns {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    gap: 32px;
  }

  .fields {
    display: flex;
    flex: 1 1 380px;
    flex-direction: column;
    gap: 18px;
  }

  ul {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--text-subtle);
    font-size: var(--font-size-md);
  }

  li.met {
    color: var(--text-2);
  }

  .tick {
    display: grid;
    width: 18px;
    height: 18px;
    place-items: center;
    border-radius: 50%;
    background: var(--white-12);
    color: var(--on-accent);
  }

  .met .tick {
    background: var(--accent);
  }

  .notes {
    display: flex;
    flex: 1 1 320px;
    flex-direction: column;
    gap: 14px;
  }

  section {
    display: flex;
    gap: 14px;
    padding: 20px;
    border: 1px solid var(--white-07);
    border-radius: 22px;
    background: var(--surface-raised);
  }

  .icon {
    display: grid;
    flex: none;
    width: 40px;
    height: 40px;
    place-items: center;
    border-radius: var(--radius-xl);
    background: var(--surface-elevated);
    color: var(--accent);
  }

  h2 {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0 0 4px;
    font-size: 1rem;
    font-weight: 600;
  }

  .badge {
    padding: 2px 8px;
    border-radius: var(--radius-full);
    background: var(--white-08);
    color: var(--text-3);
    font-size: var(--font-size-xs);
    font-weight: 700;
  }

  section p {
    margin: 0;
    color: var(--text-muted);
    font-size: var(--font-size-base);
  }
</style>
