<script lang="ts">
  import Switch from '../components/Switch.svelte';
  import { m } from '../paraglide/messages';
  import { savePrefs, type Prefs } from '../shell/session';
  import OptionGroup from './OptionGroup.svelte';
  import Section from './Section.svelte';

  /**
   * The preferences of the interface, saved on the server at each change. The shell applies
   * the accent and the language as soon as they change (routes/(app)/+layout.svelte).
   */
  let { prefs }: { prefs: Prefs } = $props();

  const accents = $derived([
    { value: '#C6F432' as const, label: m.accent_lime(), color: 'var(--accent-lime)' },
    { value: '#FF6A3D' as const, label: m.accent_orange(), color: 'var(--accent-orange)' },
    { value: '#8C9BFF' as const, label: m.accent_periwinkle(), color: 'var(--accent-periwinkle)' },
    { value: '#2FD3C6' as const, label: m.accent_teal(), color: 'var(--accent-teal)' }
  ]);
  const covers = $derived([
    { value: 'small' as const, label: m.cover_small() },
    { value: 'medium' as const, label: m.cover_medium() },
    { value: 'large' as const, label: m.cover_large() }
  ]);
  const views = $derived([
    { value: 'grid' as const, label: m.view_grid() },
    { value: 'list' as const, label: m.view_list() }
  ]);
  const languages = $derived([
    { value: 'auto' as const, label: m.language_auto() },
    { value: 'it' as const, label: m.language_it() },
    { value: 'en' as const, label: m.language_en() }
  ]);
</script>

<Section spacious title={m.profile_appearance()}>
  <OptionGroup
    label={m.profile_accent()}
    items={accents}
    value={prefs.accent}
    onchange={(accent) => savePrefs({ accent })}
  />
  <OptionGroup
    label={m.profile_covers()}
    items={covers}
    value={prefs.cover_size}
    onchange={(cover_size) => savePrefs({ cover_size })}
  />
  <OptionGroup
    label={m.profile_album_view()}
    items={views}
    value={prefs.album_view}
    onchange={(album_view) => savePrefs({ album_view })}
  />
  <OptionGroup
    label={m.profile_language()}
    items={languages}
    value={prefs.language}
    onchange={(language) => savePrefs({ language })}
  />
  <Switch
    label={m.profile_ambient()}
    description={m.profile_ambient_hint()}
    bind:checked={() => prefs.ambient, (ambient) => savePrefs({ ambient })}
  />
</Section>
