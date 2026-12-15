import { describe, expect, it } from 'vitest';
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
