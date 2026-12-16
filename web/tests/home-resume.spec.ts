import { mute, newUser, saveQueue } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { albumId, trackId } from './library';

// "Riprendi" on the Home follows the player, against the test server (tests/server.sh).
test.use({ locale: 'it-IT' });

test('"Riprendi" pauses its album while it plays, and goes on from there', async ({
  page,
  browserName
}) => {
  await newUser(page, `home-resume-${browserName}`);
  await mute(page, browserName === 'firefox');
  const album = await albumId(page, 'Ospiti');
  const answer = await page.request.get(`/api/albums/${album}`);
  const { discs } = (await answer.json()) as { discs: { tracks: { id: number }[] }[] };
  await saveQueue(
    page,
    discs.flatMap((disc) => disc.tracks.map((track) => track.id))
  );
  // The tracks of the album last 1 to 3 s: each plays the tone of 60 s, so none ends during the test.
  const long = await trackId(page, 'Lungo');
  await page.route(/\/api\/tracks\/\d+\/stream/, (route) =>
    route.continue({
      url: route
        .request()
        .url()
        .replace(/tracks\/\d+\//, `tracks/${long}/`)
    })
  );
  await page.goto('/');
  const resume = page.getByRole('region', { name: 'Riprendi' });
  const listening = page.getByRole('region', { name: 'In ascolto' });
  const opener = (title: string) =>
    page.getByRole('button', { name: `Apri il player: ${title}, ` });

  await resume.getByRole('button', { name: 'Riprendi Ospiti' }).click();
  await expect(listening.getByRole('button', { name: 'Metti in pausa Ospiti' })).toBeVisible();
  await expect(resume).toHaveCount(0);
  await expect(opener('Uno')).toBeVisible();
  await checkA11y(page);

  // Paused on the second track, it goes on with that one, not with the saved one.
  await page.keyboard.press('Shift+ArrowRight');
  await expect(opener('Due')).toBeVisible();
  await listening.getByRole('button', { name: 'Metti in pausa Ospiti' }).click();
  await resume.getByRole('button', { name: 'Riprendi Ospiti' }).click();
  await expect(listening).toBeVisible();
  await expect(opener('Due')).toBeVisible();

  // With another album in the player, it plays its own from the saved track.
  const added = page.getByRole('region', { name: 'Aggiunti di recente' });
  await added
    .getByRole('button', { name: /^Riproduci (?!Ospiti)/ })
    .first()
    .click();
  await expect(opener('Due')).toHaveCount(0);
  await resume.getByRole('button', { name: 'Riprendi Ospiti' }).click();
  await expect(listening).toBeVisible();
  await expect(opener('Uno')).toBeVisible();
});
