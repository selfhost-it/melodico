<script lang="ts">
  import { m } from '../paraglide/messages';

  /**
   * How a Subsonic app connects: the address of the server (`public_url`, else the address of this
   * page), the username, and the key as the password or the API key.
   */
  let { address, username }: { address: string; username: string } = $props();
</script>

<div class="connect">
  <h3>{m.apps_title()}</h3>
  <p>{m.apps_intro()}</p>
  <dl>
    <dt>{m.apps_address()}</dt>
    <dd class="mono">{address}</dd>
    <dt>{m.apps_username()}</dt>
    <dd class="mono">{username}</dd>
    <dt>{m.apps_password()}</dt>
    <dd>{m.apps_password_value()}</dd>
  </dl>
  <ul>
    <li>{m.apps_substreamer()}</li>
    <li>{m.apps_symfonium()}</li>
    <li>{m.apps_feishin()}</li>
  </ul>
</div>

<style>
  .connect {
    display: flex;
    flex-direction: column;
    gap: var(--space-3);
  }

  h3 {
    margin: 0;
    font-size: var(--font-size-xl);
  }

  p,
  ul {
    margin: 0;
    color: var(--text-muted);
  }

  ul {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
    padding-left: var(--space-5);
  }

  dl {
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: var(--space-2) var(--space-4);
    margin: 0;
  }

  dt {
    color: var(--text-muted);
  }

  dd {
    margin: 0;
    overflow-wrap: anywhere;
  }
</style>
