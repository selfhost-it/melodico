import { execFileSync } from 'node:child_process';
import { createServer } from 'node:http';
import type { AddressInfo } from 'node:net';

/** Audio bytes between two blocks of ICY metadata. */
const METAINT = 8000;
/** 64 kbps: the bytes of one second. */
const SECOND = 8000;

/** An MP3 tone of 30 s, made by ffmpeg as tests/server.sh makes its own. */
export function tone(): Buffer {
  return execFileSync('ffmpeg', [
    '-nostdin',
    '-loglevel',
    'error',
    '-f',
    'lavfi',
    '-i',
    'sine=frequency=330:duration=30',
    '-ac',
    '1',
    '-b:a',
    '64k',
    '-f',
    'mp3',
    'pipe:1'
  ]);
}

/** A block of ICY metadata: its length in 16 bytes, then `StreamTitle='…';` padded with zeros. */
function block(title: string): Buffer {
  const text = Buffer.from(`StreamTitle='${title}';`);
  const size = Math.ceil(text.length / 16);
  const out = Buffer.alloc(1 + size * 16);
  out[0] = size;
  text.copy(out, 1);
  return out;
}

export type Icecast = {
  url: string;
  title: string;
  /** The station closes the streams on air, as at the end of its programs. */
  end(): void;
  close(): Promise<void>;
};

/**
 * A fake Icecast server on 127.0.0.1 for the radio tests: an endless MP3 tone at its own pace, with
 * the title `title` in ICY metadata for a client that asks; change `title` to put a new one on air.
 */
export async function icecast(title: string): Promise<Icecast> {
  const audio = tone();
  const live = new Set<() => void>();
  const server = createServer((request, response) => {
    const meta = request.headers['icy-metadata'] === '1';
    response.writeHead(200, {
      'content-type': 'audio/mpeg',
      ...(meta ? { 'icy-metaint': String(METAINT) } : {})
    });
    let offset = 0;
    let sent = 0;
    const send = (bytes: number) => {
      const parts: Buffer[] = [];
      while (bytes > 0) {
        const n = Math.min(bytes, meta ? METAINT - sent : bytes, audio.length - offset);
        parts.push(audio.subarray(offset, offset + n));
        offset = (offset + n) % audio.length;
        sent += n;
        bytes -= n;
        if (meta && sent === METAINT) {
          parts.push(block(station.title));
          sent = 0;
        }
      }
      response.write(Buffer.concat(parts));
    };
    // A few seconds at once, so the player starts soon; then at the pace of the audio.
    send(3 * SECOND);
    const timer = setInterval(() => send(SECOND), 1000);
    const end = () => {
      clearInterval(timer);
      live.delete(end);
      response.end();
    };
    live.add(end);
    request.on('close', end);
  });
  await new Promise<void>((done) => server.listen(0, '127.0.0.1', done));
  const { port } = server.address() as AddressInfo;
  const station: Icecast = {
    url: `http://127.0.0.1:${port}/live.mp3`,
    title,
    end: () => live.forEach((end) => end()),
    close: () =>
      new Promise((done) => {
        server.closeAllConnections();
        server.close(() => done());
      })
  };
  return station;
}
