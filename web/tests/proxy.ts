import { createServer, request, type ServerResponse } from 'node:http';
import type { AddressInfo } from 'node:net';

/** A request that reached the server through the proxy, with its answer once the headers come. */
export type Hit = {
  url: string;
  status?: number;
  cacheControl?: string;
  /** What a stream plays as: `original` or a transcode. */
  stream?: string;
  done: boolean;
};

export type CountingProxy = {
  url: string;
  log: Hit[];
  /** Cuts the audio still on its way, as a server that restarts does: the next streams arrive whole. */
  cut(): void;
  /** Without the network: `cut`, and every connection ends at once, open or new. */
  network(on: boolean): void;
  close(): Promise<void>;
};

/**
 * A reverse proxy on 127.0.0.1 in front of `target` that logs every request that reaches the server: a
 * request the browser answers from its own cache never shows up here, unlike the request events of
 * Playwright. It drops Cross-Origin-Opener-Policy as `withoutCoop` does (fixtures.ts), without a route,
 * since a route turns the HTTP cache of the browser off. Cookies of 127.0.0.1 hold on every port.
 * With `audio`, only that many bytes of a stream arrive, and the stream stays open until `cut()`; with
 * `stream` too, only for the URLs that contain it.
 */
export async function countingProxy(
  target: string,
  audio?: number,
  stream = '/stream?'
): Promise<CountingProxy> {
  const log: Hit[] = [];
  const held = new Set<ServerResponse>();
  const server = createServer((req, res) => {
    // Logged as it arrives: a request still in flight counts too.
    const hit: Hit = { url: req.url!, done: false };
    log.push(hit);
    const up = request(
      new URL(req.url!, target),
      { method: req.method, headers: req.headers },
      (answer) => {
        const headers = { ...answer.headers };
        delete headers['cross-origin-opener-policy'];
        hit.status = answer.statusCode;
        hit.cacheControl = answer.headers['cache-control'];
        hit.stream = answer.headers['x-melodico-stream']?.toString();
        res.writeHead(answer.statusCode!, headers);
        if (audio !== undefined && req.method === 'GET' && req.url!.includes(stream)) {
          let left = audio;
          held.add(res);
          answer.on('data', (chunk: Buffer) => {
            res.write(chunk.subarray(0, left));
            left -= Math.min(left, chunk.length);
          });
          return;
        }
        // Streamed, not buffered: the live events (/api/events) never end.
        answer.pipe(res);
      }
    );
    up.on('error', () => res.destroy());
    res.on('finish', () => (hit.done = true));
    // The browser left: the request to the server goes too, or the event stream stays open.
    res.on('close', () => up.destroy());
    req.pipe(up);
  });
  let online = true;
  server.on('connection', (socket) => {
    if (!online) socket.destroy();
  });
  await new Promise<void>((done) => server.listen(0, '127.0.0.1', done));
  const { port } = server.address() as AddressInfo;
  const cut = () => {
    audio = undefined;
    held.forEach((res) => res.destroy());
  };
  return {
    url: `http://127.0.0.1:${port}`,
    log,
    cut,
    network: (on) => {
      online = on;
      if (on) return;
      cut();
      server.closeAllConnections();
    },
    close: () =>
      new Promise((done) => {
        server.closeAllConnections();
        server.close(() => done());
      })
  };
}
