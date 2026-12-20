export const healthEndpoint = 'http://127.0.0.1:3210/v1/health';

export interface Health {
  status: 'ok';
  version: string;
}

export async function fetchHealth(signal: AbortSignal, request: typeof fetch = fetch, endpoint = healthEndpoint): Promise<Health> {
  const response = await request(endpoint, {
    signal,
    cache: 'no-store',
    credentials: 'omit',
    redirect: 'error',
  });
  if (!response.ok) {
    throw new Error('Health request failed');
  }
  const payload: unknown = await response.json();
  if (typeof payload !== 'object' || payload === null || !('status' in payload) ||
      !('version' in payload) || payload.status !== 'ok' || typeof payload.version !== 'string' ||
      !/^\d+\.\d+\.\d+(?:[-+][\w.-]+)?$/.test(payload.version)) {
    throw new Error('Invalid health response');
  }
  return { status: payload.status, version: payload.version };
}
