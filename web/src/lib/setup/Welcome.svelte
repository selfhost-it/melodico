<script lang="ts">
  import Icon from '../components/Icon.svelte';
  import type { IconName } from '../components/icons';
  import Select from '../components/Select.svelte';
  import TextField from '../components/TextField.svelte';
  import { setLanguagePreference } from '../i18n/locale.svelte';
  import { m } from '../paraglide/messages';
  import { getLocale, type Locale } from '../paraglide/runtime';

  /**
   * Step 1 of the setup: what to have ready, the setup code of the log, the language of
   * the page, the address and the version of the server. The language applies at once and is not
   * saved: the admin picks theirs in the profile.
   */
  let {
    code = $bindable(''),
    error,
    address,
    version
  }: { code?: string; error?: string; address: string; version?: string } = $props();

  // Where the log is: the Compose install of docs/deployment/docker.md (from its folder deploy/) and
  // the systemd service. Commands, not translated.
  const commands = ['docker compose logs melodico', 'journalctl -u melodico'];
  const codeFormat = 'XXXX-XXXX';

  const prepare: [IconName, () => string][] = [
    ['folder', m.setup_prepare_folders],
    ['key', m.setup_prepare_code],
    ['user', m.setup_prepare_admin]
  ];
  const languages = $derived([
    { value: 'it', label: m.language_it() },
    { value: 'en', label: m.language_en() }
  ]);
  let language = $state<string>(getLocale());
</script>

<div class="welcome">
  <h1 class="page-title" tabindex="-1">{m.setup_welcome_title()}</h1>
  <p class="intro">{m.setup_welcome_intro()}</p>
  <div class="panel">
    <p class="label">{m.setup_prepare()}</p>
    <ul>
      {#each prepare as [icon, text] (icon)}
        <li><span class="icon"><Icon name={icon} size={18} /></span>{text()}</li>
      {/each}
    </ul>
    <TextField
      label={m.setup_code()}
      bind:value={code}
      autocomplete="off"
      autocapitalize="characters"
      spellcheck="false"
      placeholder={codeFormat}
      {error}
    />
    <div class="where">
      <p>{m.setup_where()}</p>
      <ul class="commands">
        {#each commands as command (command)}<li><code>{command}</code></li>{/each}
      </ul>
    </div>
  </div>
  <div class="server">
    <Select
      items={languages}
      bind:value={language}
      label={m.setup_language()}
      onchange={(value) => setLanguagePreference(value as Locale)}
    />
    <dl>
      <div>
        <dt>{m.setup_address()}</dt>
        <dd>{address}</dd>
      </div>
      {#if version}<div>
          <dt>{m.setup_version()}</dt>
          <dd class="num">{version}</dd>
        </div>{/if}
    </dl>
  </div>
</div>

<style>
  .welcome {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 28px;
    max-width: 680px;
    margin: 0 auto;
    text-align: center;
  }

  h1 {
    margin: 0;
    font-family: var(--font-display);
    /* Smaller on a phone, where "Benvenuto" at the size of the design is wider than the screen. */
    font-size: clamp(3rem, 15vw, var(--font-size-hero));
    line-height: 0.92;
    letter-spacing: -0.04em;
  }

  .intro {
    max-width: 560px;
    margin: 0;
    color: var(--text-3);
    font-size: 1.125rem;
    line-height: 1.5;
  }

  .panel {
    display: flex;
    flex-direction: column;
    align-self: stretch;
    gap: 14px;
    padding: 22px 24px;
    border: 1px solid var(--white-07);
    border-radius: 22px;
    background: var(--surface-raised);
    text-align: left;
  }

  .label {
    margin: 0;
    color: var(--text-subtle);
    font-size: var(--font-size-sm);
    font-weight: 600;
    letter-spacing: 0.14em;
    text-transform: uppercase;
  }

  ul {
    display: flex;
    flex-direction: column;
    gap: 12px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    align-items: center;
    gap: 12px;
    font-size: var(--font-size-lg);
  }

  .icon {
    display: grid;
    flex: none;
    width: 32px;
    height: 32px;
    place-items: center;
    border-radius: var(--radius-lg);
    background: var(--white-06);
    color: var(--accent);
  }

  .where {
    color: var(--text-3);
  }

  .where p {
    margin: 0 0 var(--space-2);
  }

  .commands {
    gap: var(--space-2);
  }

  code {
    display: block;
    flex: 1;
    padding: 10px 14px;
    border: 1px solid var(--white-12);
    border-radius: var(--radius-xl);
    background: var(--surface-field);
    font-family: var(--font-mono);
    user-select: all;
  }

  .server {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    align-items: center;
    gap: 12px 32px;
    text-align: left;
  }

  dl {
    display: flex;
    gap: 28px;
    margin: 0;
  }

  dt {
    color: var(--text-subtle);
    font-size: var(--font-size-sm);
  }

  dd {
    margin: 2px 0 0;
    font-weight: 600;
  }
</style>
