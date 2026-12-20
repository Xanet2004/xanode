import { spawn, type ChildProcess } from 'node:child_process';
import { once } from 'node:events';
import { mkdtemp, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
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

test('real Core lifecycle and persistent mock chat are reflected by the browser', async ({ page }) => {
  test.setTimeout(60_000);
  test.skip(!binary, 'Set XANODE_SERVER_BIN to the built server executable for the live smoke test.');
  if (!binary) return;
  await page.goto('/');
  await expect(page.getByRole('status')).toContainText('Offline', { timeout: 8000 });
  const data = await mkdtemp(join(tmpdir(), 'xanode-e2e-'));
  const start = () => spawn(binary, [], {
    env: { ...process.env, XANODE_CONFIG: config, XANODE_DATA_DIR: data },
    stdio: 'ignore',
    windowsHide: true,
  });
  let server = start();
  async function ready() {
    await expect.poll(async () => {
      try {
        const response = await fetch(healthEndpoint, { signal: AbortSignal.timeout(1000) });
        return await response.json();
      } catch {
        return null;
      }
    }, { timeout: 10000 }).toEqual(fixture);
  }
  try {
    await once(server, 'spawn');
    await ready();
    await page.getByRole('button', { name: 'Refresh status' }).click();
    await expect(page.getByRole('status')).toContainText('Online');
    await expect(page.getByText(fixture.version, { exact: true })).toBeVisible();
    await page.getByRole('textbox', { name: 'Conversation title' }).fill('First synthetic conversation');
    await page.getByRole('button', { name: 'New conversation', exact: true }).click();
    await page.getByRole('textbox', { name: 'Message', exact: true }).fill('First synthetic message');
    await page.getByRole('button', { name: 'Send', exact: true }).click();
    await expect(page.getByText('This is a deterministic local mock response.', { exact: true })).toBeVisible();
    await page.getByText('Memories', { exact: true }).click();
    await page.getByRole('textbox', { name: 'New memory' }).fill('Synthetic memory: bicycle is green');
    await page.getByRole('button', { name: 'Save memory' }).click();
    await expect(page.getByText('Synthetic memory: bicycle is green', { exact: true })).toBeVisible();
    await page.getByText('Model settings', { exact: true }).click();
    await page.getByRole('button', { name: 'Load model settings' }).click();
    await page.getByRole('spinbutton', { name: 'Output tokens' }).fill('128');
    await page.getByRole('button', { name: 'Save profile' }).click();
    await expect(page.getByText('Profile saved.')).toBeVisible();
    await page.getByRole('button', { name: 'Pin', exact: true }).click();
    await expect(page.getByText('active · revision 2 · pinned')).toBeVisible();
    await page.getByRole('textbox', { name: 'Conversation title' }).fill('Second synthetic conversation');
    await page.getByRole('button', { name: 'New conversation', exact: true }).click();
    await page.getByRole('textbox', { name: 'Message', exact: true }).fill('Second synthetic message');
    await page.getByRole('button', { name: 'Send', exact: true }).click();
    await expect(page.getByText('This is a deterministic local mock response.', { exact: true })).toBeVisible();
    await stopServer(server);
    await expect(page.getByRole('status')).toContainText('Offline', { timeout: 9000 });
    server = start();
    await once(server, 'spawn');
    await ready();
    await page.getByRole('button', { name: 'Refresh status' }).click();
    await expect(page.getByRole('status')).toContainText('Online');
    await page.getByRole('button', { name: 'First synthetic conversation', exact: true }).click();
    await expect(page.getByText('First synthetic message', { exact: true })).toBeVisible();
    await expect(page.getByText('This is a deterministic local mock response.', { exact: true })).toBeVisible();
    await page.getByRole('button', { name: 'Second synthetic conversation', exact: true }).click();
    await expect(page.getByText('Second synthetic message', { exact: true })).toBeVisible();
    await page.getByRole('button', { name: 'Load memories' }).click();
    await expect(page.getByText('Synthetic memory: bicycle is green', { exact: true })).toBeVisible();
    await page.getByRole('textbox', { name: 'Search memories' }).fill('bicycle');
    await page.getByRole('button', { name: 'Search memories', exact: true }).click();
    await expect(page.getByText('Synthetic memory: bicycle is green', { exact: true })).toBeVisible();
  } finally {
    await stopServer(server);
    await rm(data, { recursive: true, force: true });
  }
});
