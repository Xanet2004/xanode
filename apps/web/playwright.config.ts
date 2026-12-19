import { defineConfig, devices } from '@playwright/test';

const port = process.env.XANODE_E2E_PORT === '5173' ? 5173 : 4173;
const baseURL = `http://127.0.0.1:${port}`;

export default defineConfig({
  testDir: './e2e',
  use: { ...devices['Desktop Chrome'], locale: 'en-US', channel: process.env.XANODE_BROWSER_CHANNEL || undefined, baseURL },
  webServer: { command: `pnpm preview --port ${port}`, url: baseURL, reuseExistingServer: false },
});
