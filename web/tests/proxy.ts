import { createServer, request } from 'node:http';
import type { AddressInfo } from 'node:net';

/** A request that reached the server through the proxy, with its answer once the headers come. */
export type Hit = { url: string; status?: number; cacheControl?: string; done: boolean };

export type CountingProxy = { url: string; log: Hit[]; close(): Promise<void> };

/**
 * A reverse proxy on 127.0.0.1 in front of `target` that logs every request that reaches the server: a
 * request the browser answers from its own cache never shows up here, unlike the request events of
 * Playwright. It drops Cross-Origin-Opener-Policy as `withoutCoop` does (fixtures.ts), without a route,
 * since a route turns the HTTP cache of the browser off. Cookies of 127.0.0.1 hold on every port.
 */
export async function countingProxy(target: string): Promise<CountingProxy> {
  const log: Hit[] = [];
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
        res.writeHead(answer.statusCode!, headers);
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
  await new Promise<void>((done) => server.listen(0, '127.0.0.1', done));
  const { port } = server.address() as AddressInfo;
  return {
    url: `http://127.0.0.1:${port}`,
    log,
    close: () =>
      new Promise((done) => {
        server.closeAllConnections();
        server.close(() => done());
      })
  };
}
