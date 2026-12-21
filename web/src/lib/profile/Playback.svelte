<script lang="ts">
  import Switch from '../components/Switch.svelte';
  import { m } from '../paraglide/messages';
  import { savePrefs, type Prefs } from '../shell/session';
  import { qualityLabels } from '../users/labels';
  import { qualities, type Quality } from '../users/rights';
  import OptionGroup from './OptionGroup.svelte';
  import Section from './Section.svelte';

  let { prefs, maximum }: { prefs: Prefs; maximum: Quality } = $props();
  const limit = $derived(qualities.indexOf(maximum));
  const options = $derived(
    qualities.map((value, i) => ({
      value,
      label: qualityLabels[value](),
      disabled: i < limit
    }))
  );
  const gains = $derived([
    { value: 'off', label: m.playback_gain_off() },
    { value: 'track', label: m.playback_gain_track() },
    { value: 'album', label: m.playback_gain_album() }
  ] satisfies { value: Prefs['replay_gain']; label: string }[]);
  const fades = $derived(
    ([0, 3, 6, 10] as const).map((value) => ({
      value,
      label: value ? m.profile_book_seconds({ seconds: String(value) }) : m.playback_crossfade_off()
    }))
  );
</script>

<Section spacious title={m.profile_playback()}>
  <OptionGroup
    label={m.profile_quality()}
    hint={m.profile_quality_hint()}
    items={options}
    value={qualities.indexOf(prefs.stream_quality) < limit ? maximum : prefs.stream_quality}
    onchange={(stream_quality) => savePrefs({ stream_quality })}
  />
  <OptionGroup
    label={m.playback_gain()}
    hint={m.playback_gain_hint()}
    items={gains}
    value={prefs.replay_gain}
    onchange={(replay_gain) => savePrefs({ replay_gain })}
  />
  <Switch
    label={m.playback_gapless()}
    description={m.playback_gapless_hint()}
    bind:checked={() => prefs.gapless, (gapless) => savePrefs({ gapless })}
  />
  <OptionGroup
    label={m.playback_crossfade()}
    hint={m.playback_crossfade_hint()}
    items={fades}
    value={prefs.crossfade}
    onchange={(crossfade) => savePrefs({ crossfade })}
  />
</Section>
