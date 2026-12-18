import { spawn, type ChildProcess } from 'node:child_process';
import { once } from 'node:events';
import { fileURLToPath } from 'node:url';
import { expect, test } from '@playwright/test';
import { healthEndpoint } from '../src/health';
import fixture from '../../../tests/fixtures/health.json' with { type: 'json' };

const binary = process.env.XANODE_SERVER_BIN;
const config = fileURLToPath(new URL('../../../tests/fixtures/health-server.toml', import.meta.url));

async function stopServer(server: ChildProcess) {
  if (!server.pid || server.exitCode !== null || server.signalCode !== null) return;
  const exited = once(server, 'exit');
  server.kill();
  await exited;
}

test('real Core lifecycle is reflected by the browser', async ({ page }) => {
  test.skip(!binary, 'Set XANODE_SERVER_BIN to the built server executable for the live smoke test.');
  if (!binary) return;
  await page.goto('/');
  await expect(page.getByRole('status')).toContainText('Offline', { timeout: 8000 });
  const server = spawn(binary, [], {
    env: { ...process.env, XANODE_CONFIG: config },
    stdio: 'ignore',
    windowsHide: true,
  });
  try {
    await once(server, 'spawn');
    await expect.poll(async () => {
      try {
        const response = await fetch(healthEndpoint, { signal: AbortSignal.timeout(1000) });
        return await response.json();
      } catch {
        return null;
      }
    }, { timeout: 10000 }).toEqual(fixture);
    await page.getByRole('button', { name: 'Refresh status' }).click();
    await expect(page.getByRole('status')).toContainText('Online');
    await expect(page.getByText(fixture.version, { exact: true })).toBeVisible();
    await stopServer(server);
    await expect(page.getByRole('status')).toContainText('Offline', { timeout: 9000 });
  } finally {
    await stopServer(server);
  }
});
