import { describe, expect, it } from 'vitest';
import { folderRoute, settingsHref, settingsRoute, tabs } from './tabs';

describe('settings routes', () => {
  it('defaults to preferences and selects each tab by name', () => {
    expect(settingsRoute('', true)).toEqual({ tab: 'preferences' });
    for (const tab of tabs) {
      expect(settingsRoute(tab, true)).toEqual({ tab });
      expect(settingsHref(tab)).toBe('/settings/' + tab);
    }
    expect(settingsRoute('library/music/Alta marea', true)).toEqual({ tab: 'library' });
    expect(settingsHref('library', 'music/Alta%20marea')).toBe(
      '/settings/library/music/Alta%20marea'
    );
  });

  it('redirects unknown sections to settings', () => {
    for (const section of ['other', 'users/1', 'preferences/1', 'library2']) {
      expect(settingsRoute(section, true).redirect).toBe('/settings');
    }
  });

  it('redirects non-admins only on restricted tabs', () => {
    for (const section of ['', 'preferences']) {
      expect(settingsRoute(section, false)).toEqual({ tab: 'preferences' });
    }
    for (const section of ['users', 'library', 'services', 'library/audiobooks/One']) {
      expect(settingsRoute(section, false)).toEqual({
        tab: 'preferences',
        redirect: '/settings/preferences'
      });
    }
  });
});

it('separates library roots from decoded folder names', () => {
  expect(folderRoute('library')).toEqual({ root: null, names: [] });
  expect(folderRoute('library/music')).toEqual({ root: 'music', names: [] });
  expect(folderRoute('library/audiobooks/Isola/50%')).toEqual({
    root: 'audiobooks',
    names: ['Isola', '50%']
  });
});
