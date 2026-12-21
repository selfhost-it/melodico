import { redirect } from '@sveltejs/kit';
import { folderHref, namesOf } from '../../../../lib/folders/folders';
import type { PageLoad } from './$types';

export const load: PageLoad = ({ params, url }) => {
  const root = url.searchParams.get('library') === 'audiobooks' ? 'audiobooks' : 'music';
  redirect(307, folderHref(root, namesOf(params.path ?? '')));
};
