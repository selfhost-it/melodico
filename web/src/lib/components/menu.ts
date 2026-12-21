import type { Component } from 'svelte';
import type { IconName } from './icons';

/** What an entry shows: its label, a second line, its icon. */
export type MenuLabel = { label: string; hint?: string; icon?: IconName };

/**
 * An entry of a menu: an action (with `checked`, one that ticks on and off), a submenu, or a
 * separator between groups.
 */
export type MenuItem =
  | (MenuLabel & { onSelect: () => void; disabled?: boolean; checked?: boolean })
  | (MenuLabel & { submenu: Submenu })
  | { separator: true };

/** A submenu: `component` renders its entries (MenuItems.svelte) when it opens, with `props`. */
export type Submenu = {
  component: Component<Record<string, unknown>>;
  props: Record<string, unknown>;
};

/** The submenu that `component` renders with `props`. */
export function submenu<P extends Record<string, unknown>>(
  component: Component<P>,
  props: P
): Submenu {
  return { component, props } as unknown as Submenu;
}

/** `cover`: the picture; null for a track or an album without one, which shows the placeholder alone. */
export type MenuHeader = {
  title: string;
  subtitle?: string;
  cover?: string | null;
  ratio?: string;
};
