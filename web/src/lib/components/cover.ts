import { columnsFor } from '../virtual/grid';

/** The cover sizes of the album grid: the user picks one in the preferences. */
export const coverSizes = { small: 148, medium: 188, large: 236 } as const;

export type CoverSize = keyof typeof coverSizes;

/**
 * The columns of a grid of covers of `size` in `width` pixels, `gap` apart: as many covers of the size
 * as fit, and one more column for each smaller size, so the three sizes differ where few fit (a phone).
 */
export function coverColumns(width: number, size: CoverSize, gap: number): number {
  const large = columnsFor(width, coverSizes.large, gap);
  const medium = Math.max(columnsFor(width, coverSizes.medium, gap), large + 1);
  const small = Math.max(columnsFor(width, coverSizes.small, gap), medium + 1);
  return { small, medium, large }[size];
}

// Background and first color of the placeholder covers of the design.
const palettes: [string, string][] = [
  ['#1F3A5F', '#F2C14E'],
  ['#E9E3D5', '#D1495B'],
  ['#0F2E2A', '#7BD389'],
  ['#2B193D', '#FF6F59'],
  ['#F4A259', '#3D3B8E'],
  ['#111111', '#E4E4E4'],
  ['#5B8E7D', '#F2E8CF'],
  ['#D6E4F0', '#1E56A0'],
  ['#3A0CA3', '#F72585'],
  ['#264653', '#E9C46A'],
  ['#EDE7E3', '#16697A'],
  ['#1B1B1E', '#A3BCB6'],
  ['#7A1E2C', '#F6BD60'],
  ['#C9D6DF', '#52616B'],
  ['#0B3954', '#BFD7EA'],
  ['#F7D6BF', '#2E4057']
];

/** The gradient shown while a cover loads, or for an item without one: always the same for a seed. */
export function placeholder(seed: string): string {
  // FNV-1a: a cheap, stable hash.
  let h = 0x811c9dc5;
  for (let i = 0; i < seed.length; i++) h = Math.imul(h ^ seed.charCodeAt(i), 0x01000193);
  const [a, b] = palettes[(h >>> 0) % palettes.length];
  return `linear-gradient(135deg, ${a} 0%, ${a} 45%, ${b} 100%)`;
}
