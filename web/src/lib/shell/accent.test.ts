import { describe, expect, it } from 'vitest';
import css from '../styles/tokens.css?raw';
import { accentNames, applyAccent } from './accent';

describe('the accents of the preferences', () => {
  it('each name a color of the tokens', () => {
    for (const [hex, name] of Object.entries(accentNames)) {
      expect(css.toLowerCase()).toContain(`--accent-${name}: ${hex.toLowerCase()};`);
    }
  });

  it('set data-accent on the root', () => {
    const root = { dataset: {} } as HTMLElement;
    applyAccent('#8C9BFF', root);
    expect(root.dataset.accent).toBe('periwinkle');
  });
});
