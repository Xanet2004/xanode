import { afterEach, describe, expect, it, vi } from 'vitest';
import { api, serverOrigin, turnStream } from './chat';

afterEach(() => vi.unstubAllGlobals());

describe('server selection', () => {
  it('accepts verified HTTPS origins and loopback HTTP', () => {
    expect(serverOrigin('https://xanode.example:3443/')).toBe('https://xanode.example:3443');
    expect(serverOrigin('http://127.0.0.1:3210')).toBe('http://127.0.0.1:3210');
    for (const invalid of ['http://192.168.1.10:3210', 'https://user:pass@example.com', 'https://example.com/v1', 'https://example.com/?token=x']) {
      expect(() => serverOrigin(invalid)).toThrow();
    }
  });
  it('authenticates requests in headers and forbids redirects', async () => {
    const request = vi.fn(async () => new Response('[]'));
    vi.stubGlobal('fetch', request);
    await api('/models', 'GET', undefined, undefined, { origin: 'https://xanode.example', token: 'fixture' });
    expect(request).toHaveBeenCalledWith('https://xanode.example/v1/models', expect.objectContaining({ redirect: 'error', headers: new Headers({ Authorization: 'Bearer fixture' }) }));
  });
  it('parses fragmented authenticated SSE and applies terminal snapshots', async () => {
    const encoder = new TextEncoder();
    const body = new ReadableStream({ start(controller) {
      controller.enqueue(encoder.encode('event: turn.snapshot\ndata: {"te'));
      controller.enqueue(encoder.encode('xt":"a"}\n\nevent: turn.completed\ndata: {"text":"abc"}\n\n'));
      controller.close();
    } });
    const request = vi.fn(async () => new Response(body));
    vi.stubGlobal('fetch', request);
    const stream = turnStream('fixture-id', { origin: 'https://xanode.example', token: 'fixture' });
    const events: string[] = [];
    await new Promise<void>(resolve => {
      stream.addEventListener('turn.snapshot', event => events.push(event.data));
      stream.addEventListener('turn.completed', event => { events.push(event.data); stream.close(); resolve(); });
    });
    expect(events).toEqual(['{"text":"a"}', '{"text":"abc"}']);
    expect(request).toHaveBeenCalledWith('https://xanode.example/v1/turns/fixture-id/stream', expect.objectContaining({ headers: new Headers({ Accept: 'text/event-stream', Authorization: 'Bearer fixture' }) }));
  });
});
