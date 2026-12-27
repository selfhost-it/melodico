import type { components } from '../api/schema';

// The rules of a smart playlist as the editor builds them (docs/smart-playlists.md):
// the fields, their operators, the widget of each value and its range.

export type SmartRules = components['schemas']['SmartRules'];
export type SmartRule = components['schemas']['SmartRule'];
export type SmartMatch = components['schemas']['SmartMatch'];
export type SmartOrder = components['schemas']['SmartOrder'];

export type Field =
  | 'rating'
  | 'genre'
  | 'artist'
  | 'year'
  | 'plays'
  | 'last_played'
  | 'added'
  | 'favorite'
  | 'quality'
  | 'duration';

/** The fields in the order of the design. */
export const FIELDS: Field[] = [
  'rating',
  'genre',
  'artist',
  'year',
  'plays',
  'last_played',
  'added',
  'favorite',
  'quality',
  'duration'
];

/** The operators of each field, the default first. */
export const OPS: Record<Field, string[]> = {
  rating: ['gte', 'lte', 'eq'],
  genre: ['is', 'not'],
  artist: ['is', 'not'],
  year: ['gte', 'lte', 'eq'],
  plays: ['gte', 'lte', 'never'],
  last_played: ['within', 'not_within'],
  added: ['within', 'before'],
  favorite: ['is'],
  quality: ['is', 'not'],
  duration: ['gt', 'lt']
};

/** How the value of a field is picked: stars, a menu, a counter, or yes and no. */
export type Widget = 'stars' | 'menu' | 'choices' | 'stepper' | 'yesno';

export const WIDGET: Record<Field, Widget> = {
  rating: 'stars',
  genre: 'choices',
  artist: 'choices',
  year: 'stepper',
  plays: 'stepper',
  last_played: 'menu',
  added: 'menu',
  favorite: 'yesno',
  quality: 'menu',
  duration: 'stepper'
};

/** The range and step of the counters; the year goes up to this year. */
export const STEPPERS = {
  year: { min: 1950, max: new Date().getFullYear(), step: 1 },
  plays: { min: 0, max: 500, step: 5 },
  duration: { min: 1, max: 30, step: 1 }
} as const;

/** "negli ultimi …": 7 days, 30 days, 3 months, 6 months, 1 year. */
export const DAYS = [7, 30, 90, 180, 365];
export const QUALITIES = ['hires', 'lossless', 'lossy'];
export const ORDERS: SmartOrder[] = [
  'rating',
  'plays',
  'longest',
  'shortest',
  'added',
  'last_played',
  'year',
  'title',
  'artist_album',
  'random'
];
/** The choices of "Solo i primi". */
export const LIMITS = [25, 50, 100, 200];

const DEFAULTS: Record<Field, SmartRule['value']> = {
  rating: 4,
  genre: null,
  artist: null,
  year: 2020,
  plays: 20,
  last_played: 180,
  added: 30,
  favorite: true,
  quality: 'hires',
  duration: 5
};

/** A new rule on `field`: its first operator and the value of the design; `id` for a genre or an artist. */
export function newRule(field: Field, id?: number): SmartRule {
  const value = field === 'genre' || field === 'artist' ? (id ?? null) : DEFAULTS[field];
  return { field, op: OPS[field][0], value };
}

/** `rule` with the operator `op`: "mai ascoltato" takes no value, the others one. */
export function withOp(rule: SmartRule, op: string): SmartRule {
  if (op === 'never') return { field: rule.field, op, value: null };
  const value = rule.op === 'never' ? DEFAULTS[rule.field as Field] : rule.value;
  return { ...rule, op, value };
}

/** `rule` with its counter moved one step down (-1) or up (1), within its range. */
export function stepped(rule: SmartRule, direction: -1 | 1): SmartRule {
  const range = STEPPERS[rule.field as keyof typeof STEPPERS];
  const value = Number(rule.value) + direction * range.step;
  return { ...rule, value: Math.min(range.max, Math.max(range.min, value)) };
}

export type Choice = { id: number; name: string; missing?: boolean };

export const MAX_IDS = 50;

/** A single id stays a scalar on the wire. */
export function selectedIds(rule: SmartRule): number[] {
  if (Array.isArray(rule.value)) return [...new Set(rule.value)];
  return typeof rule.value === 'number' ? [rule.value] : [];
}

/** An empty picker stays in the editor until the user chooses or removes it. */
export function hasValue(rule: SmartRule): boolean {
  return (rule.field !== 'artist' && rule.field !== 'genre') || selectedIds(rule).length > 0;
}

/** A preset of the design: its key and its rules, with the genres of the library at hand. */
export type Preset = { key: string; rules: SmartRule[]; order?: SmartOrder };

/**
 * The presets of the design. "★★★★ Elettronica" needs the genre Elettronica (or Electronic) in the
 * library: without it, it is left out.
 */
export function presets(genres: Choice[]): Preset[] {
  const electronic = genres.find((g) => /^(elettronica|electronic)$/i.test(g.name.trim()));
  const all: (Preset | undefined)[] = [
    electronic && {
      key: 'electronic',
      rules: [newRule('rating'), { field: 'genre', op: 'is', value: electronic.id }]
    },
    { key: 'never', rules: [{ field: 'plays', op: 'never', value: null }] },
    { key: 'month', rules: [newRule('added')] },
    { key: 'hires', rules: [newRule('quality')] },
    {
      key: 'short',
      rules: [
        { field: 'duration', op: 'lt', value: 4 },
        { field: 'favorite', op: 'is', value: true }
      ]
    }
  ];
  const available = all.filter((p) => p !== undefined);
  available.splice(2, 0, {
    key: 'rediscoveries',
    order: 'rating',
    rules: [
      { field: 'plays', op: 'gte', value: 1 },
      { field: 'last_played', op: 'not_within', value: 90 }
    ]
  });
  return available;
}
