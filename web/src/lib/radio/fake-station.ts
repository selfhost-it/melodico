import type { Station } from './catalog';

export const station = (id: string): Station => ({
  id,
  name: `Radio ${id}`,
  homepage: '',
  countrycode: 'IT',
  place: 'Roma',
  tags: 'jazz',
  codec: 'MP3',
  bitrate: 128,
  custom: false
});
