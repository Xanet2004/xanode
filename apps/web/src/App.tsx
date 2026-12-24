import { useEffect, useState } from 'react';
import { fetchHealth, type Health } from './health';
import { localServer, serverOrigin, type ServerConnection, type Workspace } from './chat';
import { copy } from './messages';
import ChatPanel from './ChatPanel';
import MemoryPanel from './MemoryPanel';
import WorkspacePanel from './WorkspacePanel';
import packageInfo from '../package.json';

type Connection = { state: 'checking' | 'offline' } | { state: 'online' | 'incompatible'; health: Health };

export default function App() {
  const [connection, setConnection] = useState<Connection>({ state: 'checking' });
  const [refresh, setRefresh] = useState(0);
  const [server, setServer] = useState<ServerConnection>(() => {
    try { return { origin: serverOrigin(localStorage.getItem('xanode.server') || (location.protocol === 'https:' ? location.origin : localServer)), token: '' }; }
    catch { return { origin: localServer, token: '' }; }
  });
  const [address, setAddress] = useState(server.origin);
  const [token, setToken] = useState('');
  const [serverError, setServerError] = useState('');
  const [serverRevision, setServerRevision] = useState(0);
  const [workspaces,setWorkspaces]=useState<Workspace[]>([]);
  const selectWorkspace=(id:string)=>{if((server.workspace||'personal')===id)return;setServer(previous=>({...previous,workspace:id}));setServerRevision(value=>value+1);};
  const healthEndpoint = server.origin + '/v1/health';

  useEffect(() => {
    let active = true;
    let nextPoll: ReturnType<typeof setTimeout> | undefined;
    let controller: AbortController | undefined;

    async function poll() {
      controller = new AbortController();
      const requestController = controller;
      const timeout = setTimeout(() => requestController.abort(), 3000);
      try {
        const health = await fetchHealth(requestController.signal, fetch, healthEndpoint);
        if (active) setConnection({ state: health.version === packageInfo.version ? 'online' : 'incompatible', health });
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
  }, [refresh, healthEndpoint]);

  return (
    <main className="shell">
      <header className="brand"><span className="brand-mark" aria-hidden="true">X</span><span>Xanode</span></header>
      <section className="connection" aria-labelledby="connection-title">
        <h1 id="connection-title">{copy.title}</h1>
        <form onSubmit={event => { event.preventDefault(); try {
          const origin = serverOrigin(address);
          if (token && !origin.startsWith('https://')) throw new Error('Device tokens require HTTPS.');
          localStorage.setItem('xanode.server', origin); setConnection({ state: 'checking' });
          setServer({ origin, token: token.trim() }); setWorkspaces([]); setServerRevision(value => value + 1); setRefresh(value => value + 1); setServerError('');
        } catch (error) { setServerError(error instanceof Error ? error.message : 'Invalid server.'); } }}>
          <label>Server origin <input value={address} onChange={event => { setAddress(event.target.value); setToken(''); }} /></label>
          <label>Device token <input type="password" autoComplete="off" value={token} onChange={event => setToken(event.target.value)} /></label>
          <button type="submit">Connect</button>
        </form>
        {serverError && <p role="alert">{serverError}</p>}
        <div className="status" role="status" aria-live="polite">
          <span className={`indicator ${connection.state}`} aria-hidden="true" />
          <div>
            <p className="state">{copy[connection.state]}</p>
            <p className="description">{copy[`${connection.state}Description`]}</p>
          </div>
        </div>
        <dl className="details">
          <div><dt>{copy.endpoint}</dt><dd><code>{healthEndpoint}</code></dd></div>
          <div><dt>Client version</dt><dd>{packageInfo.version}</dd></div>
          <div><dt>{copy.version}</dt><dd>{'health' in connection ? connection.health.version : '—'}</dd></div>
        </dl>
        <button type="button" onClick={() => setRefresh((value) => value + 1)}>{copy.refresh}</button>
      </section>
      {server.origin.startsWith('http://127.0.0.1:') || server.origin.startsWith('http://localhost:') ? <WorkspacePanel key={`workspace-${server.origin}`} online={connection.state === 'online'} connection={server} select={selectWorkspace} workspaces={workspaces} setWorkspaces={setWorkspaces}/> : null}
      <ChatPanel key={`chat-${serverRevision}`} online={connection.state === 'online'} connection={server} workspaces={workspaces} setWorkspaces={setWorkspaces} selectWorkspace={selectWorkspace}/>
      <MemoryPanel key={`memory-${serverRevision}`} online={connection.state === 'online'} connection={server} />
    </main>
  );
}
