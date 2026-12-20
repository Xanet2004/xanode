import { useEffect, useState } from 'react';
import { fetchHealth, healthEndpoint, type Health } from './health';
import { copy } from './messages';
import ChatPanel from './ChatPanel';

type Connection = { state: 'checking' | 'offline' } | { state: 'online'; health: Health };

export default function App() {
  const [connection, setConnection] = useState<Connection>({ state: 'checking' });
  const [refresh, setRefresh] = useState(0);

  useEffect(() => {
    let active = true;
    let nextPoll: ReturnType<typeof setTimeout> | undefined;
    let controller: AbortController | undefined;

    async function poll() {
      controller = new AbortController();
      const requestController = controller;
      const timeout = setTimeout(() => requestController.abort(), 3000);
      try {
        const health = await fetchHealth(requestController.signal);
        if (active) setConnection({ state: 'online', health });
      } catch {
        if (active) setConnection({ state: 'offline' });
      } finally {
        clearTimeout(timeout);
        if (active) nextPoll = setTimeout(() => void poll(), 5000);
      }
    }

    void poll();
    return () => {
      active = false;
      clearTimeout(nextPoll);
      controller?.abort();
    };
  }, [refresh]);

  return (
    <main className="shell">
      <header className="brand"><span className="brand-mark" aria-hidden="true">X</span><span>Xanode</span></header>
      <section className="connection" aria-labelledby="connection-title">
        <h1 id="connection-title">{copy.title}</h1>
        <div className="status" role="status" aria-live="polite">
          <span className={`indicator ${connection.state}`} aria-hidden="true" />
          <div>
            <p className="state">{copy[connection.state]}</p>
            <p className="description">{copy[`${connection.state}Description`]}</p>
          </div>
        </div>
        <dl className="details">
          <div><dt>{copy.endpoint}</dt><dd><code>{healthEndpoint}</code></dd></div>
          <div><dt>{copy.version}</dt><dd>{connection.state === 'online' ? connection.health.version : '—'}</dd></div>
        </dl>
        <button type="button" onClick={() => setRefresh((value) => value + 1)}>{copy.refresh}</button>
      </section>
      <ChatPanel online={connection.state === 'online'} />
    </main>
  );
}
