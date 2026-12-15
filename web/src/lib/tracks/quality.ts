import type { components } from '../api/schema';
import { formatBytes, formatNumber, numberFormat } from '../i18n/format';
import { m } from '../paraglide/messages';
import { getLocale, type Locale } from '../paraglide/runtime';

type Quality = components['schemas']['Quality'];

/**
 * The quality column of the Tracks page: the codec, the bits and kHz of a lossless file ("24/96"), and a
 * second line with the bit rate and the size ("2.950 kbps · 45,1 MB").
 */
export function qualityOf(
  quality: Quality,
  bytes: number,
  locale: Locale = getLocale()
): { codec: string; depth: string | null; detail: string } {
  const { codec, bit_depth, sample_rate, bitrate, lossless } = quality;
  const khz = sample_rate
    ? numberFormat(locale, { maximumFractionDigits: 1 }).format(sample_rate / 1000)
    : null;
  const size = formatBytes(bytes, locale);
  return {
    codec: codec.toUpperCase(),
    depth: lossless && bit_depth && khz ? `${bit_depth}/${khz}` : null,
    detail: bitrate
      ? m.tracks_quality_detail({ bitrate: formatNumber(bitrate, locale), size }, { locale })
      : size
  };
}
