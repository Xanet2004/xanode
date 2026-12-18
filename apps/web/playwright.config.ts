import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: './e2e',
  use: { ...devices['Desktop Chrome'], locale: 'en-US', channel: process.env.XANODE_BROWSER_CHANNEL || undefined, baseURL: 'http://127.0.0.1:4173' },
  webServer: { command: 'pnpm preview', url: 'http://127.0.0.1:4173', reuseExistingServer: false },
});
