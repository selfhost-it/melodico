import { error } from '@sveltejs/kit';
import type { PageLoad } from './$types';

// Development builds only: in a production build import.meta.env.DEV is false, so the bundler drops the
// import and the demo with it.
export const load: PageLoad = async () => {
  if (import.meta.env.DEV) return { Demo: (await import('./Demo.svelte')).default };
  error(404, 'Not Found');
};
