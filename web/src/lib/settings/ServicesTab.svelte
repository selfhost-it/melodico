<script lang="ts">
  import { page } from '$app/state';
  import { aiQuery } from '../ai/ai';
  import { m } from '../paraglide/messages';
  import Section from '../profile/Section.svelte';
  import { settingsHref } from './tabs';
  import { meQuery, serverQuery } from '../shell/session';
  import PageState from '../shell/PageState.svelte';
  import AiCosts from './AiCosts.svelte';
  import AiFunctionRow from './AiFunctionRow.svelte';
  import AiLimits from './AiLimits.svelte';
  import AiProviders from './AiProviders.svelte';
  import LyricsSection from './LyricsSection.svelte';
  import MetadataProviders from './MetadataProviders.svelte';
  import Monitor from './Monitor.svelte';
  import { settingsQuery, type connectionsQuery } from './settings';

  let { connections }: { connections: ReturnType<typeof connectionsQuery> } = $props();
  const me = meQuery();
  const server = serverQuery();
  const music = $derived(!!server.data?.admin?.music_dir && me.data?.libraries.includes('music'));
  const books = $derived(
    !!server.data?.admin?.audiobooks_dir && me.data?.libraries.includes('audiobooks')
  );
  const source = $derived(m.metadata_saved_where({ link: '@' }).split('@'));
  const settings = settingsQuery(() => me.data?.role === 'admin');
  const ai = aiQuery();
  const providers = $derived(ai.data?.providers.filter((p) => p.configured) ?? []);
  const usable = $derived(providers.filter((p) => p.costs));

  // The fragment can arrive before the settings, and the connection cards above it can load later.
  let lyrics = $state<HTMLDivElement>();
  $effect(() => {
    const target = lyrics;
    if (!target || page.url.hash !== '#lyrics') return;
    const frame = requestAnimationFrame(() => {
      target.focus({ preventScroll: true });
      target.scrollIntoView();
    });
    return () => cancelAnimationFrame(frame);
  });

  $effect(() => {
    if (connections.isPending || !lyrics || page.url.hash !== '#lyrics') return;
    const active = document.activeElement;
    if (active === lyrics) lyrics.scrollIntoView();
    else if (active && lyrics.contains(active)) active.scrollIntoView({ block: 'nearest' });
  });
</script>

<PageState loading={settings.isPending} error={settings.isError} onretry={() => settings.refetch()}>
  {#if settings.data}
    <div class="panels">
      <Monitor {connections} settings={settings.data} />
      <header>
        <h2>{m.metadata_providers()}</h2>
        <p>
          {m.metadata_intro()}
          {#if music || books}
            {source[0]}<!-- eslint-disable-next-line svelte/no-navigation-without-resolve -- settingsHref resolves the section -->
            <a href={settingsHref('configuration') + '#storage'}>
              {m.settings_configuration()}
            </a>{source[1]}
          {/if}
        </p>
      </header>
      <div class="pair">
        <MetadataProviders settings={settings.data} />
      </div>
      <div id="lyrics" tabindex="-1" bind:this={lyrics}>
        <LyricsSection settings={settings.data} configured={!!music} />
      </div>
      <header>
        <h2>{m.settings_ai()}</h2>
        <p>{m.settings_ai_intro()}</p>
      </header>
      <AiCosts />
      <div class="pair">
        <Section title={m.settings_ai_providers()}>
          <p class="hint">{m.settings_ai_privacy()}</p>
          {#if ai.data}
            <AiProviders providers={ai.data.providers} />
          {:else if ai.isError}
            <p role="alert">{m.settings_ai_failed()}</p>
          {/if}
        </Section>
        <Section title={m.settings_ai_functions()}>
          <p class="hint">{m.settings_ai_functions_hint()}</p>
          {#if ai.data && providers.length}
            {#if !usable.length}<p>{m.settings_ai_no_provider()}</p>{/if}
            {#each ai.data.functions as fn (fn.name)}
              {#if fn.name === 'cover_prompt' || fn.name === 'cover_image'}
                <AiFunctionRow {fn} providers={usable} />
              {/if}
            {/each}
          {/if}
          <AiLimits limits={settings.data.ai} />
        </Section>
      </div>
    </div>
  {/if}
</PageState>

<style>
  .panels {
    display: flex;
    flex-direction: column;
    gap: var(--space-6);
    max-width: 1180px;
  }
  .panels :global(h2) {
    margin: 0;
    font-family: var(--font-display);
    line-height: 1.1;
    letter-spacing: var(--tracking-display);
  }
  .panels :global(header h2) {
    font-size: 1.75rem;
  }
  .panels > header {
    padding-top: 28px;
    border-top: 1px solid var(--white-08);
    margin-bottom: -8px;
  }
  p {
    margin: var(--space-1) 0 0;
    color: var(--text-muted);
  }
  a {
    text-decoration: underline;
    text-underline-offset: 3px;
    font-weight: 600;
    color: var(--text);
  }
  .hint {
    margin-top: -10px;
    font-size: var(--font-size-md);
  }
  .pair {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(min(440px, 100%), 1fr));
    gap: var(--space-6);
    align-items: start;
  }
</style>
