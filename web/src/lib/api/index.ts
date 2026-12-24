import { goto } from '$app/navigation';
import { toast } from '../components/toast.svelte';
import { createApi } from './client';

/** The client of the REST API of the app: a 401 opens the sign-in page, a 403 shows a toast. */
export const api = createApi({
  actions: {
    // The address carries the page to come back to (`next`), which resolve() cannot type.
    // eslint-disable-next-line svelte/no-navigation-without-resolve
    signIn: (url) => void goto(url),
    notify: (message) => void toast(message)
  },
  here: () => location.pathname + location.search
});

export { body, type JsonAnswer } from './client';
export { ApiError } from './errors';
export { connection, connectEvents, live } from './events.svelte';
export { keys, queryClient } from './queries';
