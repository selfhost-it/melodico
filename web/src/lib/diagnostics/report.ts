import { perHour, SAMPLE_MS, type PlaybackMeter } from './meter';

/** Only the fixed aggregate records cross this boundary. No clock, player or raw reading. */
export function report(meter: PlaybackMeter, duration: number) {
  const { music, audiobook, radio } = meter.media;
  return {
    duration_seconds: duration,
    coverage: {
      single_tab: true,
      timeline_only: true,
      sample_interval_seconds: SAMPLE_MS / 1000,
      ...meter.coverage
    },
    music: { ...music, ...meter.music, ...perHour(music) },
    audiobook: { ...audiobook, ...meter.audiobook, ...perHour(audiobook) },
    radio: { ...radio, ...meter.radio, ...perHour(radio), stall_seconds: radio.rebuffer_seconds }
  };
}

export type Report = ReturnType<typeof report>;

export function json(result: Report) {
  return JSON.stringify(
    result,
    (_, value) => (typeof value === 'number' ? Math.round(value * 1000) / 1000 : value),
    2
  );
}

export function download(result: Report) {
  const url = URL.createObjectURL(new Blob([json(result)], { type: 'application/json' }));
  const link = document.createElement('a');
  link.href = url;
  link.download = 'melodico-playback.json';
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}
