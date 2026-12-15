/** The letters of the alphabetical index of the design: '#' for names that start with no letter. */
export const ALPHABET = ['#', ...'ABCDEFGHIJKLMNOPQRSTUVWXYZ'];

/** The index letter of a name: its first character without accents, upper case; '#' if not A to Z. */
export function letterOf(name: string): string {
  // NFKD as the sort keys of the server (melodico_core::search::sort_key): "Ｓ" is "S".
  const first = name.trim().normalize('NFKD').charAt(0).toUpperCase();
  return first >= 'A' && first <= 'Z' ? first : '#';
}

/** The index of the first name of each letter, in a list sorted by name. */
export function firstIndexByLetter(names: readonly string[]): Map<string, number> {
  const first = new Map<string, number>();
  names.forEach((name, i) => {
    const letter = letterOf(name);
    if (!first.has(letter)) first.set(letter, i);
  });
  return first;
}
