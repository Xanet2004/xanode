import { expect, test } from '@playwright/test';
import fixture from '../../../tests/fixtures/health.json' with { type: 'json' };
import { healthEndpoint } from '../src/health';

test('displays offline, reconnects and reports the Core version', async ({ page }) => {
  for (const route of ['models', 'conversations']) {
    await page.route(`http://127.0.0.1:3210/v1/${route}`, r => r.fulfill({ json: [], headers: { 'Access-Control-Allow-Origin': new URL(page.url()).origin } }));
  }
  await page.route(healthEndpoint, (route) => route.abort());
  await page.goto('/');
  await expect(page.getByRole('status')).toContainText('Offline');
  await page.unroute(healthEndpoint);
  await page.route(healthEndpoint, (route) => route.fulfill({ json: fixture, headers: { 'Access-Control-Allow-Origin': new URL(page.url()).origin } }));
  await page.getByRole('button', { name: 'Refresh status' }).click();
  await expect(page.getByRole('status')).toContainText('Online');
  await expect(page.getByText(fixture.version, { exact: true }).last()).toBeVisible();
  await page.unroute(healthEndpoint);
  await page.route(healthEndpoint, (route) => route.fulfill({ json: { ...fixture, version: '0.0.1' }, headers: { 'Access-Control-Allow-Origin': new URL(page.url()).origin } }));
  await page.getByRole('button', { name: 'Refresh status' }).click();
  await expect(page.getByRole('status')).toContainText('Incompatible Core');
  await page.unroute(healthEndpoint);
  await page.route(healthEndpoint, (route) => route.abort());
  await expect(page.getByRole('status')).toContainText('Offline', { timeout: 9000 });
});
