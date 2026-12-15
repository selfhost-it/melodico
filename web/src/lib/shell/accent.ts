import type { components } from '../api/schema';

type Accent = components['schemas']['Accent'];

/** The name of each accent of the preferences, as `data-accent` on <html> (styles/tokens.css). */
export const accentNames = {
  '#C6F432': 'lime',
  '#FF6A3D': 'orange',
  '#8C9BFF': 'periwinkle',
  '#2FD3C6': 'teal'
} as const satisfies Record<Accent, string>;

/** Paints the whole app with `accent` at once: every color of the accent is `var(--accent)`. */
export function applyAccent(accent: Accent, root: HTMLElement = document.documentElement): void {
  root.dataset.accent = accentNames[accent];
}
