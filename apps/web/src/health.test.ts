import { describe, expect, it, vi } from 'vitest';
import fixture from '../../../tests/fixtures/health.json';
import { fetchHealth, healthEndpoint } from './health';

describe('Core health contract', () => {
  it('accepts the shared server fixture without credentials', async () => {
    const request = vi.fn<typeof fetch>().mockResolvedValue(Response.json(fixture));
    const signal = new AbortController().signal;
    await expect(fetchHealth(signal, request)).resolves.toEqual(fixture);
    expect(request).toHaveBeenCalledWith(healthEndpoint, {
      signal, cache: 'no-store', credentials: 'omit', redirect: 'error',
    });
  });

  it('rejects unsuccessful HTTP responses', async () => {
    const request = vi.fn<typeof fetch>().mockResolvedValue(new Response('', { status: 503 }));
    await expect(fetchHealth(new AbortController().signal, request)).rejects.toThrow('Health request failed');
  });

  it.each([null, {}, { status: 'offline', version: '0.0.1' }, { status: 'ok', version: '' }])(
    'rejects invalid payload %j', async (payload) => {
      const request = vi.fn<typeof fetch>().mockResolvedValue(Response.json(payload));
      await expect(fetchHealth(new AbortController().signal, request)).rejects.toThrow('Invalid health response');
    },
  );

  it('propagates connection failures for the offline UI', async () => {
    const request = vi.fn<typeof fetch>().mockRejectedValue(new TypeError('Connection failed'));
    await expect(fetchHealth(new AbortController().signal, request)).rejects.toThrow();
  });
});
