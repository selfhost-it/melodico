/**
 * What stands for an artist without a picture ("Nessuna immagine"): the first letter
 * of the first two words of the name, upper case. "Mira Sol" is "MS", "Sole & Luna" "SL".
 */
export function initials(name: string): string {
  return name
    .split(/\s+/)
    .map((word) => Array.from(word)[0] ?? '')
    .filter((first) => /[\p{L}\p{N}]/u.test(first))
    .slice(0, 2)
    .join('')
    .toUpperCase();
}
