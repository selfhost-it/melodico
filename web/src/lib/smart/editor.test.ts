import { describe, expect, it } from 'vitest';
import { Editor } from './editor.svelte';
import { newRule, presets, stepped, withOp } from './rules';

const genres = [
  { id: 3, name: 'Jazz' },
  { id: 7, name: 'Elettronica' }
];

describe('the rules', () => {
  it('start a rule with the first operator and the value of the design', () => {
    expect(newRule('rating')).toEqual({ field: 'rating', op: 'gte', value: 4 });
    expect(newRule('genre', 3)).toEqual({ field: 'genre', op: 'is', value: 3 });
    expect(newRule('last_played')).toEqual({ field: 'last_played', op: 'within', value: 180 });
  });

  it('drop the value of "mai ascoltato" and give it back after', () => {
    const never = withOp(newRule('plays'), 'never');
    expect(never).toEqual({ field: 'plays', op: 'never', value: null });
    expect(withOp(never, 'lte')).toEqual({ field: 'plays', op: 'lte', value: 20 });
    expect(withOp(newRule('rating'), 'eq').value).toBe(4);
  });

  it('keep a counter within its range', () => {
    expect(stepped(newRule('plays'), 1).value).toBe(25);
    expect(stepped({ field: 'plays', op: 'gte', value: 0 }, -1).value).toBe(0);
    expect(stepped({ field: 'duration', op: 'gt', value: 30 }, 1).value).toBe(30);
    expect(stepped({ field: 'year', op: 'gte', value: 1950 }, -1).value).toBe(1950);
  });

  it('offer "★★★★ Elettronica" only with that genre in the library', () => {
    expect(presets(genres).map((p) => p.key)).toEqual([
      'electronic',
      'never',
      'rediscoveries',
      'month',
      'hires',
      'short'
    ]);
    expect(presets(genres)[0].rules[1]).toEqual({ field: 'genre', op: 'is', value: 7 });
    expect(presets([{ id: 1, name: 'Electronic' }])[0].key).toBe('electronic');
    expect(presets([genres[0]])[0].key).toBe('never');
  });
});

describe('the editor', () => {
  it('keeps edits made before the genres arrive, even after removing every row', () => {
    const editor = new Editor();
    expect(editor.pristine).toBe(true);
    editor.name = 'My list';
    expect(editor.pristine).toBe(false);
    editor.name = null;
    editor.add(newRule('genre'));
    editor.remove(editor.rows[0].key);
    expect(editor.pristine).toBe(false);
  });

  it('omits empty selections and keeps preview keys aligned', () => {
    const editor = new Editor();
    editor.add(newRule('genre'));
    editor.add(newRule('rating'));
    editor.add(newRule('artist'));
    expect(editor.incomplete).toBe(true);
    expect(editor.rules.rules).toEqual([newRule('rating')]);
    expect(editor.ready.map((row) => row.key)).toEqual([editor.rows[1].key]);
    editor.update(editor.rows[0].key, { ...newRule('genre'), value: [1, 2] });
    editor.update(editor.rows[2].key, newRule('artist', 3));
    expect(editor.incomplete).toBe(false);
    expect(editor.rules.rules.map((rule) => rule.value)).toEqual([[1, 2], 4, 3]);
    editor.update(editor.rows[2].key, { ...newRule('artist'), value: [] });
    expect(editor.incomplete).toBe(true);
    expect(editor.rules.rules).toHaveLength(2);
  });

  it('puts Rediscoveries third, with all past plays outside 90 days and no rating floor', () => {
    for (const choices of [genres, []]) {
      const editor = new Editor();
      editor.order = 'random';
      editor.setMatch('any');
      const preset = presets(choices)[2];
      expect(preset.key).toBe('rediscoveries');
      editor.pick(preset);
      expect(editor.rules).toEqual({
        v: 1,
        match: 'all',
        order: 'rating',
        limit: null,
        rules: [
          { field: 'plays', op: 'gte', value: 1 },
          { field: 'last_played', op: 'not_within', value: 90 }
        ]
      });
    }
  });

  it('reads saved rules and gives them back', () => {
    const saved = {
      v: 1,
      match: 'any' as const,
      rules: [newRule('rating'), newRule('favorite')],
      order: 'random' as const,
      limit: 25
    };
    const editor = new Editor(saved, 'Mia');
    expect(editor.rules).toEqual(saved);
    expect(editor.name).toBe('Mia');
    editor.limitOn = false;
    expect(editor.rules.limit).toBeNull();
  });

  it('unpicks the preset when the rules change, and a preset frees the name', () => {
    const editor = new Editor(undefined, 'Mia');
    editor.pick(presets(genres)[1]);
    expect(editor.preset).toBe('never');
    expect(editor.name).toBeNull();
    expect(editor.rules.rules).toEqual([{ field: 'plays', op: 'never', value: null }]);

    editor.add(newRule('duration'));
    expect(editor.preset).toBeNull();
    const [first, second] = editor.rows;
    expect(first.key).not.toBe(second.key);
    editor.update(second.key, stepped(second.rule, 1));
    expect(editor.rules.rules[1].value).toBe(6);
    editor.remove(first.key);
    expect(editor.rules.rules).toEqual([{ field: 'duration', op: 'gt', value: 6 }]);
    editor.pick(presets(genres)[2]);
    editor.setMatch('any');
    expect(editor.preset).toBeNull();
    expect(editor.rules.match).toBe('any');
  });
});
