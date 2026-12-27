import { m } from '../paraglide/messages';
import { selectedIds, type Field, type SmartOrder, type SmartRule } from './rules';

// The texts of the rules, in the language of the interface.

export const FIELD_LABEL: Record<Field, () => string> = {
  rating: m.smart_field_rating,
  genre: m.smart_field_genre,
  artist: m.smart_field_artist,
  year: m.smart_field_year,
  plays: m.smart_field_plays,
  last_played: m.smart_field_last_played,
  added: m.smart_field_added,
  favorite: m.smart_field_favorite,
  quality: m.smart_field_quality,
  duration: m.smart_field_duration
};

const OP_LABEL: Record<string, () => string> = {
  gte: m.smart_op_at_least,
  lte: m.smart_op_at_most,
  eq: m.smart_op_exactly,
  is: m.smart_op_is,
  not: m.smart_op_is_not,
  never: m.smart_op_never,
  within: m.smart_op_within,
  not_within: m.smart_op_not_within,
  before: m.smart_op_before,
  gt: m.smart_op_more_than,
  lt: m.smart_op_less_than
};

/** The operator `op` of `field`: the year reads "dal", "fino al", "è". */
export function opLabel(field: string, op: string): string {
  if (field === 'genre' || field === 'artist') {
    return op === 'is' ? m.smart_op_one_of() : m.smart_op_none_of();
  }
  if (field === 'year') {
    if (op === 'gte') return m.smart_op_from();
    if (op === 'lte') return m.smart_op_up_to();
    if (op === 'eq') return m.smart_op_is();
  }
  return OP_LABEL[op]?.() ?? op;
}

const DAY_LABEL: Record<number, () => string> = {
  7: m.smart_days_7,
  30: m.smart_days_30,
  90: m.smart_days_90,
  180: m.smart_days_180,
  365: m.smart_days_365
};

export const dayLabel = (days: number): string => DAY_LABEL[days]?.() ?? String(days);

const QUALITY_LABEL: Record<string, () => string> = {
  hires: m.smart_quality_hires,
  lossless: m.smart_quality_lossless,
  lossy: m.smart_quality_lossy
};

export const qualityLabel = (quality: string): string => QUALITY_LABEL[quality]?.() ?? quality;

const ORDER_LABEL: Record<SmartOrder, () => string> = {
  rating: m.smart_order_rating,
  plays: m.smart_order_plays,
  longest: m.smart_order_longest,
  shortest: m.smart_order_shortest,
  added: m.smart_order_added,
  last_played: m.smart_order_last_played,
  year: m.smart_order_year,
  title: m.smart_order_title,
  artist_album: m.smart_order_artist_album,
  random: m.smart_order_random
};

export const orderLabel = (order: SmartOrder): string => ORDER_LABEL[order]();

/** The names of genres and artists by id, for the rules that name them. */
export type Names = { genres: Map<number, string>; artists: Map<number, string> };

/** Names in selection order, including ids no longer known to the library. */
export function choiceLabel(ids: number[], names: Map<number, string>): string {
  const values = ids
    .slice(0, 3)
    .map((id) => names.get(id) ?? m.smart_missing_id({ id }))
    .join(', ');
  if (ids.length === 4) return m.smart_choice_one_more({ values });
  return ids.length <= 3 ? values : m.smart_choice_rest({ values, count: ids.length - 3 });
}

/** The value of `rule` as text: "4 stelle", "Jazz", "30 giorni", "Sì", "5 min". */
export function valueLabel(rule: SmartRule, names: Names): string {
  const v = rule.value;
  switch (rule.field) {
    case 'rating':
      return m.rating_stars({ count: Number(v) });
    case 'genre':
    case 'artist':
      return choiceLabel(selectedIds(rule), rule.field === 'genre' ? names.genres : names.artists);
    case 'last_played':
    case 'added':
      return dayLabel(Number(v));
    case 'favorite':
      return v ? m.smart_yes() : m.smart_no();
    case 'quality':
      return qualityLabel(String(v));
    case 'duration':
      return m.smart_minutes({ count: Number(v) });
    default:
      return v == null ? '' : String(v);
  }
}

/** A rule of the page of a smart playlist: "Voto" and "almeno 4 stelle", "Preferito" and "Sì". */
export function ruleText(rule: SmartRule, names: Names): { field: string; value: string } {
  const field = FIELD_LABEL[rule.field as Field]?.() ?? rule.field;
  const single =
    (rule.field === 'genre' || rule.field === 'artist') && selectedIds(rule).length === 1;
  const op =
    rule.field === 'favorite' ? '' : single ? OP_LABEL[rule.op]() : opLabel(rule.field, rule.op);
  return { field, value: [op, valueLabel(rule, names)].filter(Boolean).join(' ') };
}

/** "Ordinati per voto più alto", ", solo i primi 50" with a limit. */
export function orderNote(order: SmartOrder, limit?: number | null): string {
  const label = orderLabel(order);
  return limit
    ? m.smart_ordered_by_limit({ order: label, limit })
    : m.smart_ordered_by({ order: label });
}
