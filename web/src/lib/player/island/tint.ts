import { contrast, over, parseColor } from '../../styles/contrast';

const surface = parseColor('#15151b');
const muted = parseColor('#a1a1aa');

function hexOf(r: number, g: number, b: number): string {
  return '#' + [r, g, b].map((v) => Math.round(v).toString(16).padStart(2, '0')).join('');
}

/** Keep the muted text readable even at the brightest end of the panel gradient. */
export function panelTint(hex: string | null | undefined): string | null {
  if (!hex || !/^#[0-9a-f]{6}$/i.test(hex)) return null;
  const { r, g, b } = parseColor(hex);
  for (let step = 50; step >= 0; step--) {
    const factor = step / 50;
    const tint = hexOf(r * factor, g * factor, b * factor);
    const top = over({ ...parseColor(tint), a: 0.55 }, surface);
    // Rounding the mix to 8-bit channels can push a borderline color below 4.5.
    const painted = { r: Math.round(top.r), g: Math.round(top.g), b: Math.round(top.b), a: 1 };
    if (contrast(muted, top) >= 4.5 && contrast(muted, painted) >= 4.5) return tint;
  }
  return null;
}

/** Ignore transparent pixels around the artwork. */
export function averageColor(data: Uint8ClampedArray): string | null {
  let r = 0,
    g = 0,
    b = 0,
    count = 0;
  for (let i = 0; i + 3 < data.length; i += 4) {
    if (data[i + 3] < 128) continue;
    r += data[i];
    g += data[i + 1];
    b += data[i + 2];
    count++;
  }
  return count ? hexOf(r / count, g / count, b / count) : null;
}

const colors = new Map<string, string | null>();

/** Sample same-origin artwork. A failed request can be retried on the next open. */
export async function imageTint(src: string): Promise<string | null> {
  if (colors.has(src)) return colors.get(src) ?? null;
  try {
    const image = new Image();
    image.src = src;
    await image.decode();
    const canvas = document.createElement('canvas');
    canvas.width = canvas.height = 16;
    const context = canvas.getContext('2d');
    if (!context) return null;
    context.drawImage(image, 0, 0, 16, 16);
    const color = averageColor(context.getImageData(0, 0, 16, 16).data);
    colors.set(src, color);
    return color;
  } catch {
    return null;
  }
}
