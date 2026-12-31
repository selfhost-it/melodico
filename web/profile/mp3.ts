import { execFileSync } from 'node:child_process';
import { once } from 'node:events';
import { createServer } from 'node:http';

/** The same pipe encode for both tracks. Never put the fixture in the tab's JS heap. */
function encode(seconds: number) {
  return execFileSync(
    'ffmpeg',
    [
      '-nostdin',
      '-loglevel',
      'error',
      '-f',
      'lavfi',
      '-i',
      `sine=frequency=1000:sample_rate=48000:duration=${seconds}`,
      '-ac',
      '2',
      '-b:a',
      '128k',
      '-f',
      'mp3',
      'pipe:1'
    ],
    { maxBuffer: 16 * 1024 * 1024 }
  );
}

/** Encode unequal durations only for the mixed queue profile. */
export async function mp3(seconds: number, next = seconds) {
  const first = encode(seconds);
  const second = seconds === next ? first : encode(next);
  const requests: { track: string; media: boolean; bytes: number }[] = [];
  let active = 0;
  let peak = 0;
  const server = createServer((req, res) => {
    if (req.url === '/') {
      res.setHeader('Content-Type', 'text/html');
      res.end('<!doctype html><title>Player profile</title>');
      return;
    }
    const match = req.url?.match(/^\/api\/tracks\/([78])\/stream\?/);
    if (!match || req.method !== 'GET') {
      res.writeHead(404).end();
      return;
    }
    const body = match[1] === '7' ? first : second;
    const request = { track: match[1], media: req.headers['sec-fetch-dest'] === 'audio', bytes: 0 };
    requests.push(request);
    peak = Math.max(peak, ++active);
    res.once('close', () => active--);
    // A transcode always starts at the beginning and has no Content-Length or ranges.
    res.writeHead(200, {
      'Content-Type': 'audio/mpeg',
      'Cache-Control': 'no-store',
      'X-Melodico-Stream': 'mp3_128',
      'X-Melodico-Duration': String(match[1] === '7' ? seconds : next)
    });
    function send() {
      while (!res.destroyed && request.bytes < body.length) {
        const chunk = body.subarray(request.bytes, request.bytes + 65536);
        request.bytes += chunk.length;
        if (!res.write(chunk)) {
          res.once('drain', send);
          return;
        }
      }
      res.end();
    }
    send();
  });
  server.listen(0, '127.0.0.1');
  await once(server, 'listening');
  const address = server.address();
  if (!address || typeof address === 'string') throw new Error('Expected TCP');
  return {
    url: `http://127.0.0.1:${address.port}`,
    report() {
      // Each request covers a prefix of one of the two recordings.
      const bytes = requests.reduce((sum, r) => sum + r.bytes, 0);
      const unique = ['7', '8'].reduce((sum, track) => {
        const lengths = requests.filter((r) => r.track === track).map((r) => r.bytes);
        return sum + Math.max(0, ...lengths);
      }, 0);
      const traffic = {
        encoded: first.length,
        peak,
        active,
        bytes,
        duplicate: bytes - unique,
        requests: requests.splice(0)
      };
      peak = active;
      return traffic;
    },
    close() {
      server.close();
      server.closeAllConnections();
    }
  };
}
