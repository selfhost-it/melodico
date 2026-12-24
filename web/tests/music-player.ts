import { spawn } from 'node:child_process';
import { mkdtempSync, existsSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import type { Page } from '@playwright/test';
import { test as base, expect, signIn } from './fixtures';
import { trackId } from './library';

// Firefox needs a real-time output clock even on machines without a sound card.
// Each worker has its own null sink, accessible only inside its private directory.
export const test = base.extend({
  // The player tests keep Web Audio in WebKit too (withoutWebAudio, fixtures.ts).
  webkitWebAudio: true,
  launchOptions: [
    async ({ launchOptions, browserName }, use) => {
      if (browserName !== 'firefox') return use(launchOptions);
      const dir = mkdtempSync(join(tmpdir(), 'music-'));
      const socket = join(dir, 'pulse');
      const pulse = spawn(
        'pulseaudio',
        [
          '-n',
          '--daemonize=no',
          '--exit-idle-time=-1',
          '--use-pid-file=no',
          '--load=module-null-sink sink_name=music rate=48000',
          '--load=module-native-protocol-unix socket=' +
            socket +
            ' auth-anonymous=1 auth-cookie-enabled=0'
        ],
        {
          // Keep each daemon off the shared session bus, including X11 autolaunch.
          // Otherwise concurrent workers compete for the name org.PulseAudio1.
          env: {
            ...process.env,
            DBUS_SESSION_BUS_ADDRESS: undefined,
            DISPLAY: undefined,
            XDG_RUNTIME_DIR: dir,
            PULSE_RUNTIME_PATH: dir
          },
          stdio: 'inherit'
        }
      );
      try {
        await expect.poll(() => existsSync(socket)).toBe(true);
        await use({
          ...launchOptions,
          env: {
            ...process.env,
            ...launchOptions.env,
            LD_LIBRARY_PATH: [process.env.PLAYWRIGHT_PULSE_LIB, process.env.LD_LIBRARY_PATH]
              .filter(Boolean)
              .join(':'),
            PULSE_SERVER: 'unix:' + socket
          } as Record<string, string>
        });
      } finally {
        pulse.kill();
        rmSync(dir, { recursive: true, force: true });
      }
    },
    { scope: 'worker' }
  ]
});

export async function openPlayer(page: Page, titles: string[], params: string) {
  await signIn(page);
  const ids = await Promise.all(
    titles.map((t) => trackId(page, t, t === 'Lungo' ? undefined : 'Senza pause'))
  );
  await page.goto('/dev/player?tracks=' + ids.join(',') + '&' + params);
  await page.getByRole('button', { name: 'Play ' + titles[0] }).click();
  await expect(page.getByTestId('state')).toHaveText('playing');
  return ids;
}
