<script lang="ts">
  import Button from '../components/Button.svelte';
  import Icon from '../components/Icon.svelte';
  import Select from '../components/Select.svelte';
  import { m } from '../paraglide/messages';
  import Segmented from './Segmented.svelte';
  import { dayLabel, FIELD_LABEL, opLabel, qualityLabel } from './labels';
  import {
    DAYS,
    FIELDS,
    newRule,
    OPS,
    QUALITIES,
    STEPPERS,
    stepped,
    WIDGET,
    withOp,
    type Field,
    type SmartRule
  } from './rules';

  type Named = { id: number; name: string };

  /**
   * A rule of the editor: "Se", "e" or "o", the field, the operator and the
   * value (stars, a menu, a counter, or yes and no), the tracks that meet it, and its remove button.
   */
  let {
    rule,
    n,
    conj,
    hits,
    genres,
    artists,
    onchange,
    onremove
  }: {
    rule: SmartRule;
    /** The number of the rule, from 1, in the names of its controls. */
    n: number;
    conj: string;
    hits?: number;
    genres: Named[];
    artists: Named[];
    onchange: (rule: SmartRule) => void;
    onremove: () => void;
  } = $props();

  const field = $derived(rule.field as Field);
  const widget = $derived(rule.op === 'never' ? undefined : WIDGET[field]);
  const fields = $derived(FIELDS.map((f) => ({ value: f, label: FIELD_LABEL[f]() })));
  const ops = $derived(OPS[field].map((op) => ({ value: op, label: opLabel(field, op) })));
  const named = (list: Named[]) => list.map((x) => ({ value: String(x.id), label: x.name }));
  const values = $derived(
    field === 'genre'
      ? named(genres)
      : field === 'artist'
        ? named(artists)
        : field === 'quality'
          ? QUALITIES.map((q) => ({ value: q, label: qualityLabel(q) }))
          : DAYS.map((d) => ({ value: String(d), label: dayLabel(d) }))
  );
  const range = $derived(STEPPERS[field as keyof typeof STEPPERS]);
  const number = $derived(Number(rule.value));

  function pickField(value: string) {
    const f = value as Field;
    const first = f === 'genre' ? genres[0]?.id : f === 'artist' ? artists[0]?.id : undefined;
    onchange(newRule(f, first));
  }

  function pickValue(value: string) {
    onchange({ ...rule, value: field === 'quality' ? value : Number(value) });
  }
</script>

<li class="rule">
  <span class="conj" class:first={n === 1}>{conj}</span>
  <Select
    items={fields}
    value={field}
    label={m.smart_rule_field({ n })}
    hideLabel
    onchange={pickField}
  />
  {#if ops.length > 1}
    <Select
      items={ops}
      value={rule.op}
      label={m.smart_rule_op({ n })}
      hideLabel
      onchange={(op) => onchange(withOp(rule, op))}
    />
  {:else}
    <span class="op">{ops[0].label}</span>
  {/if}
  {#if widget === 'stars'}
    <span class="stars" role="group" aria-label={m.smart_rule_value({ n })}>
      {#each [1, 2, 3, 4, 5] as s (s)}
        <button
          type="button"
          class="star"
          class:on={s <= number}
          aria-label={m.rating_stars({ count: s })}
          aria-pressed={s === number}
          onclick={() => onchange({ ...rule, value: s })}
        >
          <Icon name="star" size={20} />
        </button>
      {/each}
    </span>
  {:else if widget === 'menu'}
    <Select
      items={values}
      value={String(rule.value ?? '')}
      label={m.smart_rule_value({ n })}
      hideLabel
      onchange={pickValue}
    />
  {:else if widget === 'stepper' && range}
    <span class="stepper" role="group" aria-label={m.smart_rule_value({ n })}>
      <Button
        variant="icon"
        icon="minus"
        label={m.smart_decrease()}
        disabled={number <= range.min}
        onclick={() => onchange(stepped(rule, -1))}
      />
      <span class="num" aria-live="polite">
        {field === 'duration' ? m.smart_minutes({ count: number }) : number}
      </span>
      <Button
        variant="icon"
        icon="plus"
        label={m.smart_increase()}
        disabled={number >= range.max}
        onclick={() => onchange(stepped(rule, 1))}
      />
    </span>
  {:else if widget === 'yesno'}
    <Segmented
      label={m.smart_rule_value({ n })}
      options={[
        { key: true, label: m.smart_yes() },
        { key: false, label: m.smart_no() }
      ]}
      value={rule.value === true}
      onpick={(yes) => onchange({ ...rule, value: yes })}
    />
  {/if}
  <span class="hits num">{hits === undefined ? '' : m.tracks_count({ count: hits })}</span>
  <Button variant="icon" icon="trash" label={m.smart_rule_remove()} onclick={onremove} />
</li>

<style>
  .rule {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-2) var(--space-3);
    padding: var(--space-3) var(--space-4);
    border: 1px solid var(--white-08);
    border-radius: var(--radius-lg);
    background: var(--white-04);
  }

  .conj {
    width: 2.5ch;
    color: var(--accent);
    font-weight: 600;
  }

  .conj.first {
    color: var(--text-subtle);
  }

  .op {
    color: var(--text-2);
  }

  .stars {
    display: inline-flex;
  }

  .star {
    display: grid;
    place-items: center;
    min-width: 36px;
    min-height: 44px;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--icon-off);
    cursor: pointer;
  }

  .star.on {
    color: var(--accent);
  }

  .stepper {
    display: inline-flex;
    align-items: center;
    gap: var(--space-1);
  }

  .stepper .num {
    min-width: 6ch;
    text-align: center;
    font-weight: 600;
  }

  .hits {
    margin-left: auto;
    color: var(--text-subtle);
    font-size: var(--font-size-sm);
  }
</style>
