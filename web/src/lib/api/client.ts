import createClient, { type Middleware } from 'openapi-fetch';
import { type ErrorActions, react, toApiError } from './errors';
import type { paths } from './schema';

/** The two branches of openapi-fetch for a request with a required JSON object or array. */
export type JsonAnswer<T extends object> = { data?: T } & ({ data: object } | { error: unknown });

/** Only for endpoints that promise JSON data. HTTP failures already threw in errorMiddleware. */
export function body<T extends object>(answer: JsonAnswer<T>): T {
  if (answer.data === undefined) throw new Error('Expected a REST response body');
  return answer.data;
}

/** Every answer that is not ok becomes a thrown ApiError, after the reaction of `actions`. */
export function errorMiddleware(actions: ErrorActions, here: () => string): Middleware {
  return {
    async onResponse({ request, response }) {
      if (response.ok) return undefined;
      const error = await toApiError(response);
      if (request.method === 'GET') request.signal.throwIfAborted();
      react(error, here(), actions);
      throw error;
    }
  };
}

export type ApiOptions = {
  actions: ErrorActions;
  /** The page open now, path and query: the sign-in page comes back to it. */
  here: () => string;
  /** The origin of the server; '' is the origin of the page. */
  baseUrl?: string;
  fetch?: (request: Request) => Promise<Response>;
};

/**
 * A typed client of the REST API. The paths of the schema already start with /api (`api.GET('/api/albums')`),
 * so the base is the origin. The session cookie goes with every request (same origin).
 */
export function createApi({ actions, here, baseUrl = '', fetch }: ApiOptions) {
  const client = createClient<paths>({ baseUrl, credentials: 'same-origin', fetch });
  client.use(errorMiddleware(actions, here));
  return client;
}
