import {
  hasValue,
  type Preset,
  type SmartMatch,
  type SmartOrder,
  type SmartRule,
  type SmartRules
} from './rules';

/** A rule of the editor, with a key of its own for its row. */
export type Row = { key: number; rule: SmartRule };

/**
 * The state of the rules editor: how the rules combine, the rules, the order,
 * "Solo i primi", the preset picked and the name. A change of the rules unpicks the preset.
 */
export class Editor {
  match: SmartMatch = $state('all');
  rows: Row[] = $state([]);
  order: SmartOrder = $state('rating');
  limitOn = $state(false);
  limit = $state(50);
  preset: string | null = $state(null);
  /** The name the user typed; null while the name follows the rules. */
  name: string | null = $state(null);
  #next = 0;

  constructor(rules?: SmartRules, name?: string) {
    if (rules) {
      this.match = rules.match;
      this.rows = rules.rules.map((rule) => this.#row(rule));
      this.order = rules.order;
      this.limitOn = rules.limit != null;
      this.limit = rules.limit ?? 50;
    }
    this.name = name ?? null;
  }

  #row(rule: SmartRule): Row {
    return { key: this.#next++, rule };
  }

  /** A late default must not replace edits, even if the user removed every row. */
  get pristine(): boolean {
    return (
      this.#next === 0 &&
      this.name === null &&
      this.match === 'all' &&
      this.order === 'rating' &&
      !this.limitOn &&
      this.limit === 50
    );
  }

  /** Only rows with a complete value enter the preview and receive a count. */
  get ready(): Row[] {
    return this.rows.filter(({ rule }) => hasValue(rule));
  }

  get incomplete(): boolean {
    return this.ready.length !== this.rows.length;
  }

  /** The rules as the API takes them. */
  get rules(): SmartRules {
    return {
      v: 1,
      match: this.match,
      rules: this.ready.map((r) => r.rule),
      order: this.order,
      limit: this.limitOn ? this.limit : null
    };
  }

  setMatch(match: SmartMatch): void {
    this.match = match;
    this.preset = null;
  }

  add(rule: SmartRule): void {
    this.rows.push(this.#row(rule));
    this.preset = null;
  }

  update(key: number, rule: SmartRule): void {
    const row = this.rows.find((r) => r.key === key);
    if (row) row.rule = rule;
    this.preset = null;
  }

  remove(key: number): void {
    this.rows = this.rows.filter((r) => r.key !== key);
    this.preset = null;
  }

  /** The rules of `preset`, all to be met; the name follows them again. */
  pick(preset: Preset): void {
    this.match = 'all';
    this.rows = preset.rules.map((rule) => this.#row(rule));
    this.preset = preset.key;
    if (preset.order) this.order = preset.order;
    this.name = null;
  }
}
