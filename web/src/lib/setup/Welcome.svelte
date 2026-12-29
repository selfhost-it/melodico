<script lang="ts">
  import Icon from '../components/Icon.svelte';
  import type { IconName } from '../components/icons';
  import Select from '../components/Select.svelte';
  import TextField from '../components/TextField.svelte';
  import { setLanguagePreference } from '../i18n/locale.svelte';
  import { m } from '../paraglide/messages';
  import { getLocale, type Locale } from '../paraglide/runtime';

  /**
   * Step 1 of the setup: what to have ready, where the log has the setup code, the code, the language of
   * the page, the address and the version of the server. The language applies at once and is not
   * saved: the admin picks theirs in the profile.
   */
  let {
    code = $bindable(''),
    error,
    address,
    version
  }: { code?: string; error?: string; address: string; version?: string } = $props();

  const codeFormat = 'XXXX-XXXX';

  const prepare: [IconName, () => string][] = [
    ['folder', m.setup_prepare_folders],
    ['key', m.setup_prepare_code],
    ['user', m.setup_prepare_admin]
  ];
  // One row for each way to install, of which the user has one: the Compose install of
  // docs/deployment/docker.md, the Linux and NixOS systemd services, a web interface for containers.
  // Names and commands are not translated. "Setup code" is the text of the log (setup.rs of the server).
  const places: { icon: IconName; name: () => string; how?: () => string; command?: string }[] = [
    {
      icon: 'docker',
      name: () => 'Docker',
      how: m.setup_where_docker,
      command: "docker compose logs melodico | grep 'Setup code'"
    },
    {
      icon: 'nixos',
      name: m.setup_where_linux,
      command: "sudo journalctl -u melodico | grep 'Setup code' | tail -1"
    },
    { icon: 'desktop', name: m.setup_where_other, how: m.setup_where_other_how }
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
    <p class="label" id="setup-where">{m.setup_where()}</p>
    <p class="which">{m.setup_where_which()}</p>
    <ul aria-labelledby="setup-where">
      {#each places as { icon, name, how, command } (icon)}
        <li class="place">
          <span class="icon logo"><Icon name={icon} size={18} /></span>
          <div>
            <p class="name">{name()}</p>
            {#if how}<p class="how">{how()}</p>{/if}
            {#if command}<code>{command}</code>{/if}
          </div>
        </li>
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

  #setup-where {
    margin-top: var(--space-2);
  }

  .which {
    margin: 0;
    color: var(--text-3);
    font-size: var(--font-size-base);
  }

  .place {
    align-items: flex-start;
  }

  .place > div {
    flex: 1;
    min-width: 0;
  }

  .logo {
    color: var(--text);
  }

  .name,
  .how {
    margin: 0;
  }

  .name {
    font-weight: 600;
    /* As high as the icon, so the name sits beside its middle. */
    line-height: 32px;
  }

  .how {
    color: var(--text-muted);
    font-size: var(--font-size-base);
  }

  code {
    display: block;
    margin-top: var(--space-2);
    padding: 10px 14px;
    border: 1px solid var(--white-12);
    border-radius: var(--radius-xl);
    background: var(--surface-field);
    font-family: var(--font-mono);
    font-size: var(--font-size-base);
    /* A command longer than a phone is wide wraps in its box. */
    overflow-wrap: anywhere;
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
