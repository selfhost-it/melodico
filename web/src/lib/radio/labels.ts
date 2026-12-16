/** A label on the map: its centre and size in px, and the stations of its place. */
export type Label = {
  x: number;
  y: number;
  width: number;
  height: number;
  stations: number;
  /** The label of the place chosen: it always shows. */
  pinned?: boolean;
};

/** The height of a marker of the map in px: one line of small text in its pill. */
export const LABEL_HEIGHT = 32;

/** Wide characters: Hangul, Hiragana, Katakana, the CJK scripts and full-width forms. */
const WIDE =
  /[\u1100-\u115f\u2e80-\u303e\u3041-\u33ff\u3400-\u4dbf\u4e00-\u9fff\ua000-\ua4cf\uac00-\ud7a3\uf900-\ufaff\ufe30-\ufe4f\uff00-\uff60\uffe0-\uffe6\u{20000}-\u{3fffd}]/gu;

/**
 * About the width of a marker in px, from its text: the name and the count in small bold text,
 * 7.2 px a character (a little more than most) and twice that for a wide one, as 東 is about 12 px,
 * plus the paddings, the gap and the border.
 */
export function labelWidth(name: string, count: string): number {
  const text = name + count;
  return Math.ceil((text.length + (text.match(WIDE)?.length ?? 0)) * 7.2) + 40;
}

/**
 * The labels that can show without covering one another, in their order: the pinned first, then
 * those of the most stations, each only if it covers none taken before it, `gap` px apart. One that
 * would cover another may stand whole rows above or below its point, up to `slack` px away: a country
 * and its main city are at the same point, which no zoom takes apart.
 */
export function readable<T extends Label>(labels: T[], slack = 0, gap = 4): T[] {
  const order = labels
    .map((label, i) => ({ label, i }))
    .sort(
      (a, b) =>
        Number(!!b.label.pinned) - Number(!!a.label.pinned) ||
        b.label.stations - a.label.stations ||
        a.i - b.i
    );
  const taken: T[] = [];
  const covers = (a: Label, b: Label) =>
    Math.abs(a.x - b.x) * 2 < a.width + b.width + 2 * gap &&
    Math.abs(a.y - b.y) * 2 < a.height + b.height + 2 * gap;
  const shown = new Map<number, T>();
  for (const { label, i } of order) {
    const tries = [label];
    // One px more than the gap: the sums are not exact.
    const row = label.height + gap + 1;
    for (let dy = row; dy <= slack; dy += row) {
      tries.push({ ...label, y: label.y - dy }, { ...label, y: label.y + dy });
    }
    const free = label.pinned ? label : tries.find((l) => !taken.some((t) => covers(t, l)));
    if (free) {
      taken.push(free);
      shown.set(i, free);
    }
  }
  return labels.flatMap((_, i) => shown.get(i) ?? []);
}
