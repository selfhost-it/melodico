<script lang="ts">
  import { m } from '../paraglide/messages';
  import { ruleText } from './labels';
  import { artistNamesQuery, genresQuery } from './queries';
  import type { SmartRules } from './rules';

  /** The rules of a smart playlist on its page: "Voto" "almeno 4 stelle". */
  let { smart }: { smart: SmartRules } = $props();

  const genres = genresQuery();
  const artists = artistNamesQuery(() => smart.rules.some((r) => r.field === 'artist'));
  const names = $derived({
    genres: new Map((genres.data ?? []).map((g) => [g.id, g.name])),
    artists: new Map((artists.data ?? []).map((a) => [a.id, a.name]))
  });
</script>

{#if smart.rules.length}
  <ul class="rules" aria-label={m.page_playlist_rules()}>
    {#each smart.rules as rule, i (i)}
      {@const text = ruleText(rule, names)}
      <li><span class="field">{text.field}</span> {text.value}</li>
    {/each}
  </ul>
{/if}

<style>
  .rules {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    padding: var(--space-1) var(--space-3);
    border: 1px solid var(--white-12);
    border-radius: var(--radius-full);
    background: var(--white-04);
    color: var(--text-2);
    font-size: var(--font-size-sm);
  }

  .field {
    color: var(--text-muted);
  }
</style>
