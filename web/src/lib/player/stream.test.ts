import { describe, expect, it } from 'vitest';
import { AudioEngine } from './engine.svelte';
import { FakeAudio } from './fake-audio';
import { streamUrl, support } from './stream';

describe('what the browser plays', () => {
  it('lists the formats canPlayType does not play, so the server transcodes them', () => {
    const chrome = new FakeAudio(
      ['ogg', 'webm'],
      ['audio/mp4; codecs="alac"', 'audio/aiff', 'audio/x-wavpack', 'audio/x-ape']
    );
    const found = support(chrome);
    expect(found).toEqual({ opus: 'ogg', unplayable: ['alac', 'aiff', 'wavpack', 'ape'] });
    expect(streamUrl(7, found)).toBe(
      '/api/tracks/7/stream?quality=auto&opus=ogg&unplayable=alac%2Caiff%2Cwavpack%2Cape'
    );
  });

  it('asks for nothing more when the browser plays every format', () => {
    const found = support(new FakeAudio(['ogg']));
    expect(found).toEqual({ opus: 'ogg', unplayable: [] });
    expect(streamUrl(7, found, 12.5)).toBe(
      '/api/tracks/7/stream?quality=auto&opus=ogg&offset=12.500'
    );
  });
});

describe('preferred streaming quality', () => {
  it.each([
    ['original', 'auto'],
    ['320', '320'],
    ['128', '128']
  ] as const)('requests %s', (quality, sent) => {
    const url = streamUrl(1, { opus: 'ogg', unplayable: [] }, 0, quality);
    expect(url).toContain(`quality=${sent}&`);
  });

  it('keeps the active stream on seeks and replaces a preload at the previous quality', async () => {
    const audio = new FakeAudio();
    const spare = new FakeAudio();
    const elements = [audio, spare];
    let quality: '320' | '128' = '320';
    const heads: string[] = [];
    const engine = new AudioEngine({
      create: () => elements.shift() as unknown as HTMLAudioElement,
      quality: () => quality,
      fetch: async (url) => {
        heads.push(String(url));
        return new Response(null, { headers: { 'X-Melodico-Stream': 'mp3_320' } });
      }
    });
    engine.play({ id: 1, duration_ms: 60_000 });
    engine.next = { id: 2, duration_ms: 60_000 };
    audio.at(55);
    expect(spare.src).toContain('quality=320');
    quality = '128';
    engine.seek(20);
    await new Promise((resolve) => setTimeout(resolve));
    expect(heads[0]).toContain('quality=320');
    expect(audio.src).toContain('quality=320');
    expect(audio.src).toContain('offset=20.000');
    engine.skip();
    expect(audio.src).toContain('/2/stream?quality=128');
  });
});
