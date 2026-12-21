import { redirect } from '@sveltejs/kit';
import { settingsHref } from '../../../lib/settings/tabs';

export function load() {
  redirect(307, settingsHref('preferences'));
}
