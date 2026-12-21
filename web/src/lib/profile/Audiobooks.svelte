<script lang="ts">
  import { speeds } from '../audiobooks/book-prefs';
  import Switch from '../components/Switch.svelte';
  import { numberFormat } from '../i18n/format';
  import { m } from '../paraglide/messages';
  import { getLocale } from '../paraglide/runtime';
  import { savePrefs, type Prefs } from '../shell/session';
  import OptionGroup from './OptionGroup.svelte';
  import Section from './Section.svelte';

  let { prefs }: { prefs: Prefs } = $props();

  const format = (n: number) => numberFormat(getLocale(), {}).format(n);
  const rates = $derived(speeds.map((value) => ({ value, label: format(value) + '×' })));
  const seconds = <T extends number>(value: T) => ({
    value,
    label: m.profile_book_seconds({ seconds: format(value) })
  });
  const back = $derived(([10, 15, 30] as const).map(seconds));
  const forward = $derived(([15, 30, 60] as const).map(seconds));
</script>

<Section spacious title={m.lib_audiobooks()}>
  <OptionGroup
    label={m.profile_book_speed()}
    hint={m.profile_book_speed_hint()}
    items={rates}
    value={prefs.book_speed}
    onchange={(book_speed) => savePrefs({ book_speed })}
  />
  <OptionGroup
    label={m.profile_book_back()}
    items={back}
    value={prefs.book_skip_back}
    onchange={(book_skip_back) => savePrefs({ book_skip_back })}
  />
  <OptionGroup
    label={m.profile_book_forward()}
    items={forward}
    value={prefs.book_skip_forward}
    onchange={(book_skip_forward) => savePrefs({ book_skip_forward })}
  />
  <Switch
    label={m.profile_book_finish()}
    description={m.profile_book_finish_hint()}
    bind:checked={
      () => prefs.book_auto_finish, (book_auto_finish) => savePrefs({ book_auto_finish })
    }
  />
</Section>
