import type { Page } from '@playwright/test';
import { checkA11y, expect, homeHeading, test } from './fixtures';
import { create, creates, fillAdmin, refusal, start, waiting, type Folders } from './setup-steps';

// The setup of the first start, steps 2 and 4: the folders of the
// configuration, then the first scan.
test.use({ locale: 'it-IT' });

const music = { path: '/srv/media/musica', state: 'readable' } as const;
const audiobooks = { path: '/srv/media/audiolibri', state: 'readable' } as const;

const continueButton = (page: Page) => page.getByRole('button', { name: 'Continua' });

/** Step 2 with `folders`: Continua stays off, with `hint` beside it and the step does not change. */
async function blocked(page: Page, folders: Folders, hint: string) {
  await waiting(page, folders);
  await start(page);
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Dove sono i tuoi file?');
  await expect(continueButton(page)).toHaveAttribute('aria-disabled', 'true');
  await expect(page.getByText(hint)).toBeVisible();
  // Off for assistive technology, the button still takes a click: it must do nothing.
  await continueButton(page).click({ force: true });
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Dove sono i tuoi file?');
}

test('a music folder not found stops at step 2', async ({ page }) => {
  const missing = { path: '/media/musica', state: 'not_found' } as const;
  await blocked(page, { music_dir: missing, audiobooks_dir: audiobooks }, 'Correggi le cartelle');
  const card = page.getByRole('region', { name: 'Musica' });
  await expect(card.getByText('/media/musica')).toBeVisible();
  await expect(card).toContainText(
    'Cartella non trovata. Controlla il percorso e il volume montato nel container.'
  );
  await expect(page.getByRole('region', { name: 'Audiolibri' })).toContainText('Cartella trovata');
  await checkA11y(page);
});

test.describe('with errors', () => {
  test.use({ expectedErrors: [/status of 401/] });

  test('after the restart for a folder, the old code says it changed', async ({ page }) => {
    const missing = { path: '/media/musica', state: 'not_found' } as const;
    await blocked(
      page,
      { music_dir: missing, audiobooks_dir: null },
      'riavvia il server, poi ricomincia con il nuovo codice del log.'
    );
    // The server restarted with the folder fixed, and a new code.
    await page.route('**/api/setup/check', (route) =>
      route.fulfill(refusal(401, 'invalid_setup_code'))
    );
    await page.getByRole('button', { name: 'Indietro' }).click();
    await page.getByRole('button', { name: 'Inizia' }).click();
    await expect(page.getByRole('alert')).toHaveText(
      'Il codice di setup è cambiato perché il server si è riavviato. Copia il nuovo codice dal log.'
    );
    await expect(page.getByLabel('Codice di setup')).toHaveValue('');
    await checkA11y(page);

    await page.route('**/api/setup/check', (route) =>
      route.fulfill({ json: { music_dir: music } })
    );
    await page.getByLabel('Codice di setup').fill('WXYZ-2345');
    await page.getByRole('button', { name: 'Inizia' }).click();
    await expect(page.getByRole('region', { name: 'Musica' })).toContainText('Cartella trovata');
    await expect(continueButton(page)).not.toHaveAttribute('aria-disabled', 'true');
  });
});

test('a folder the server cannot read stops at step 2', async ({ page }) => {
  const locked = { path: '/srv/media/audiolibri', state: 'unreadable' } as const;
  await blocked(page, { music_dir: music, audiobooks_dir: locked }, 'Correggi le cartelle');
  await expect(page.getByRole('region', { name: 'Audiolibri' })).toContainText(
    'Il server non può leggere la cartella.'
  );
  await checkA11y(page);
});

test('an empty music folder warns, and the setup goes on', async ({ page }) => {
  // A share not mounted yet, or a Docker volume on a folder that Docker created.
  const empty = { path: '/music', state: 'empty' } as const;
  await waiting(page, { music_dir: empty, audiobooks_dir: null });
  await start(page);
  await expect(page.getByRole('region', { name: 'Musica' })).toContainText(
    'La cartella è vuota. Se la musica è su un disco di rete, controlla che sia montato, poi riavvia il server.'
  );
  await checkA11y(page);
  await continueButton(page).click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Crea l’amministratore');
});

test('without a music folder the setup cannot go on', async ({ page }) => {
  await blocked(
    page,
    { music_dir: null, audiobooks_dir: audiobooks },
    'Serve almeno la cartella della musica.'
  );
  await expect(page.getByRole('region', { name: 'Musica' })).toContainText(
    'Nessuna cartella per la musica nella configurazione del server.'
  );
  await checkA11y(page);
});

test('without an audiobooks folder the setup goes on', async ({ page }) => {
  await waiting(page, { music_dir: music, audiobooks_dir: null });
  await start(page);
  await expect(page.getByRole('region', { name: 'Audiolibri' })).toContainText(
    'Nessuna cartella per gli audiolibri. Puoi aggiungerla dopo, nella configurazione del server.'
  );
  await checkA11y(page);
  await continueButton(page).click();
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Crea l’amministratore');
});

test('from the code to the scan finished', async ({ page }) => {
  await waiting(page, { music_dir: music, audiobooks_dir: audiobooks });
  await creates(page);
  let scan: unknown = {
    running: {
      id: 9,
      partial: false,
      state: 'running',
      percent: 40,
      counters: { files: 1200, files_done: 480, albums_added: 5 }
    }
  };
  await page.route('**/api/library/scan', (route) => route.fulfill({ json: scan }));
  await start(page);
  await expect(page.getByRole('region', { name: 'Musica' })).toContainText('Cartella trovata');
  await checkA11y(page);
  await continueButton(page).click();
  await fillAdmin(page);
  await create(page);

  await expect(page.getByRole('heading', { level: 1 })).toHaveText('Tutto pronto');
  await expect(page.getByText('/srv/media/audiolibri')).toBeVisible();
  await expect(page.getByText('Scansione della libreria in corso')).toBeVisible();
  await expect(page.getByText('480 di 1.200 file')).toBeVisible();
  await expect(page.getByRole('progressbar')).toHaveAttribute('aria-valuenow', '40');
  // The admin exists: the steps before do not open again.
  const steps = page.getByRole('navigation', { name: 'Passi della configurazione' });
  await expect(steps.getByRole('button', { name: 'Amministratore' })).toHaveAttribute(
    'aria-disabled',
    'true'
  );
  await expect(page.getByRole('button', { name: 'Indietro' })).toBeHidden();
  await checkA11y(page);

  scan = {
    last: {
      id: 9,
      partial: false,
      state: 'done',
      percent: 100,
      finished_at: 1_765_100_000,
      counters: { files: 1200, files_done: 1200, albums_added: 14 }
    }
  };
  await expect(page.getByText('Scansione finita')).toBeVisible();
  await expect(page.getByText('14 album pronti.')).toBeVisible();
  await checkA11y(page);
  await page.getByRole('button', { name: 'Apri la libreria' }).click();
  await expect(page.getByRole('heading', { level: 1, name: homeHeading })).toBeVisible();
});
