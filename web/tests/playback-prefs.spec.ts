import { newUser } from './accounts';
import { checkA11y, expect, test } from './fixtures';

test.use({ locale: 'it-IT' });

test('playback preferences follow the user and the interface language', async ({ page }) => {
  await newUser(page, 'playback-prefs');
  await page.goto('/settings/preferences');
  const group = (name: string) => page.getByRole('radiogroup', { name });
  const gain = group('Volume uniforme (ReplayGain)');
  const gapless = page.getByRole('switch', { name: 'Senza pause tra i brani' });
  const fade = group('Dissolvenza incrociata');
  await expect(gain.getByRole('radio', { name: 'Per album' })).toBeChecked();
  await expect(gain).toHaveAccessibleDescription(
    '“Per album” tiene le differenze di volume tra i brani dello stesso album.'
  );
  await expect(gapless).toBeChecked();
  await expect(gapless).toHaveAccessibleDescription(
    'Per gli album dal vivo e quelli con brani uniti.'
  );
  await expect(fade.getByRole('radio', { name: 'Spenta' })).toBeChecked();
  await expect(fade).toHaveAccessibleDescription(
    'Tra due brani dello stesso album non c’è dissolvenza.'
  );
  await checkA11y(page);

  for (const [control, key, value] of [
    [gain.getByRole('radio', { name: 'Spento' }), 'replay_gain', 'off'],
    [gain.getByRole('radio', { name: 'Per brano' }), 'replay_gain', 'track'],
    [gapless, 'gapless', false],
    [fade.getByRole('radio', { name: '3 s' }), 'crossfade', 3],
    [fade.getByRole('radio', { name: '10 s' }), 'crossfade', 10],
    [fade.getByRole('radio', { name: '6 s' }), 'crossfade', 6]
  ] as const) {
    const saved = page.waitForResponse(
      (r) => r.url().endsWith('/api/me/prefs') && r.request().method() === 'PUT'
    );
    await control.click();
    const response = await saved;
    expect(response.ok()).toBe(true);
    expect(response.request().postDataJSON()[key]).toBe(value);
  }
  await page.reload();
  await expect(gain.getByRole('radio', { name: 'Per brano' })).toBeChecked();
  await expect(gapless).not.toBeChecked();
  await expect(fade.getByRole('radio', { name: '6 s' })).toBeChecked();

  await group('Lingua').getByRole('radio', { name: 'English' }).click();
  await expect(
    group('Even volume (ReplayGain)').getByRole('radio', { name: 'Per track' })
  ).toBeChecked();
  await expect(
    page.getByRole('switch', { name: 'No gaps between tracks' })
  ).toHaveAccessibleDescription('For live albums and albums with joined tracks.');
  await expect(group('Crossfade')).toHaveAccessibleDescription(
    'No crossfade between two tracks of the same album.'
  );
  await checkA11y(page);
});
