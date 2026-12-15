import { describe, expect, it } from 'vitest';
import { contrast, over, parseColor, type Rgba } from './contrast';
import css from './tokens.css?raw';

// The WCAG AA contrast rules, checked on the tokens as tokens.css writes them.
const root = css.slice(css.indexOf(':root {'), css.indexOf('}'));
const tokens = new Map([...root.matchAll(/--([\w-]+):\s*([^;]+);/g)].map((m) => [m[1], m[2]]));

function color(name: string): Rgba {
  const value = tokens.get(name);
  if (value === undefined) throw new Error(`no token --${name}`);
  const ref = /^var\(--([\w-]+)\)$/.exec(value);
  return ref ? color(ref[1]) : parseColor(value);
}

const bg = color('bg');
const menu = color('surface-menu');
/** Every background text sits on: the surfaces and the hover and selected overlays of the design. */
const surfaces: [string, Rgba][] = [
  ...[
    'bg',
    'surface-sidebar',
    'surface-field',
    'surface-dialog',
    'surface-raised',
    'surface-menu',
    'surface-elevated',
    'surface-high',
    'surface-island'
  ].map((n): [string, Rgba] => [n, color(n)]),
  ...['white-04', 'white-05', 'white-06', 'white-08', 'white-12'].map((n): [string, Rgba] => [
    `${n} on bg`,
    over(color(n), bg)
  ]),
  ['white-07 on surface-menu', over(color('white-07'), menu)]
];
const texts = ['text-strong', 'text', 'text-2', 'text-3', 'text-muted', 'text-subtle', 'danger'];
const accents = ['accent-lime', 'accent-orange', 'accent-periwinkle', 'accent-teal'];

/** The pairs under `min`, as "fg on bg: ratio". */
function failing(fgs: string[], min: number): string[] {
  return fgs.flatMap((fg) =>
    surfaces
      .map(([name, s]) => [name, contrast(color(fg), s)] as const)
      .filter(([, ratio]) => ratio < min)
      .map(([name, ratio]) => `${fg} on ${name}: ${ratio.toFixed(2)}`)
  );
}

describe('design tokens', () => {
  it('are read from tokens.css', () => {
    expect(tokens.size).toBeGreaterThan(50);
  });

  it('give every text color at least 4.5:1 on every surface', () => {
    expect(failing(texts, 4.5)).toEqual([]);
  });

  it('give the accents, used for text and icons, at least 4.5:1 on every surface', () => {
    expect(failing(accents, 4.5)).toEqual([]);
  });

  it('give off-state icons and the focus ring at least 3:1 on every surface', () => {
    expect(failing(['icon-off', 'focus'], 3)).toEqual([]);
  });

  it('give the text on an accent at least 4.5:1', () => {
    for (const a of accents)
      expect(contrast(color('on-accent'), color(a))).toBeGreaterThanOrEqual(4.5);
  });

  it('give the dark text of a selected chip at least 4.5:1', () => {
    expect(contrast(bg, color('text'))).toBeGreaterThanOrEqual(4.5);
  });

  it('default the accent to lime', () => {
    expect(color('accent')).toEqual(color('accent-lime'));
  });
});
