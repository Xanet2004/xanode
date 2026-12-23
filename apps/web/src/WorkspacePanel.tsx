import { useState } from 'react';
import { api, type ServerConnection } from './chat';

interface Workspace { id: string; kind: string; title: string; archived: boolean }
interface ArchiveStatus { configured: boolean; outbox: { pending: number; conflicts: number; verified: number; cached: number } }
interface ProjectRoot { id: string; device: string; writable: boolean; git?: {branch: string; commit: string} | null; instructions?: string | null }
interface ProjectSummary { roots: ProjectRoot[]; tasks: {id: string; title: string}[]; decisions: {id: string; text: string}[] }

export default function WorkspacePanel({ online, connection, select }: { online: boolean; connection: ServerConnection; select: (id: string) => void }) {
  const [workspaces, setWorkspaces] = useState<Workspace[]>([]);
  const [grants, setGrants] = useState<string[]>([]);
  const [status, setStatus] = useState<ArchiveStatus | null>(null);
  const [title, setTitle] = useState('');
  const [kind, setKind] = useState('project');
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [project, setProject] = useState<{workspace:string; value:ProjectSummary} | null>(null);
  const current = connection.workspace || 'personal';
  const request = <T,>(path: string, method = 'GET', body?: unknown) => api<T>(path, method, body, undefined, connection);
  async function load() {
    setWorkspaces(await request<Workspace[]>('/workspaces'));
    setGrants(await request<string[]>(`/workspaces/${current}/grants`));
    setStatus(await request<ArchiveStatus>('/storage/status'));
  }
  async function action(job: () => Promise<void>) {
    setBusy(true); setError('');
    try { await job(); } catch (e) { setError(e instanceof Error ? e.message : 'Workspace request failed.'); }
    finally { setBusy(false); }
  }
  const selected = workspaces.find(w => w.id === current);
  return <section className="memory-panel" aria-label="Workspaces">
    <strong>Workspace: {selected?.title || (current === 'personal' ? 'Personal' : current)}</strong>
    <button disabled={!online || busy} onClick={() => void action(load)}>Load workspaces</button>
    {workspaces.length > 0 && <>
      <label>Active workspace <select disabled={busy} value={current} onChange={event => { const id=event.target.value; void action(async()=>{setGrants(await request<string[]>(`/workspaces/${id}/grants`));select(id);}); }}>
        {workspaces.filter(w => !w.archived).map(w => <option key={w.id} value={w.id}>{w.title} ({w.kind})</option>)}
      </select></label>
      <label>Title <input value={title} onChange={event => setTitle(event.target.value)} maxLength={200} /></label>
      <label>Type <select value={kind} onChange={event => setKind(event.target.value)}><option value="project">Project</option><option value="story">Story</option></select></label>
      <button disabled={busy || !title.trim()} onClick={() => void action(async () => { await request('/workspaces', 'POST', {title,kind}); setTitle(''); await load(); })}>Create workspace</button>
      <button disabled={busy || !title.trim()} onClick={() => void action(async () => { await request(`/workspaces/${current}`,'POST',{title,archived:false}); setTitle(''); await load(); })}>Rename workspace</button>
      {selected && !['personal','global'].includes(current) && <button disabled={busy} onClick={() => void action(async () => { await request(`/workspaces/${current}`,'POST',{title:selected.title,archived:true}); setWorkspaces(await request<Workspace[]>('/workspaces'));setGrants(await request<string[]>('/workspaces/personal/grants'));select('personal'); })}>Archive workspace</button>}
      {workspaces.filter(w=>w.archived).map(w=><button key={w.id} disabled={busy} onClick={()=>void action(async()=>{await request(`/workspaces/${w.id}`,'POST',{title:w.title,archived:false});await load();})}>Restore {w.title}</button>)}
      <strong>Read access to other workspaces</strong>
      {workspaces.filter(w => !w.archived && w.id !== current).map(w => <label key={w.id}><input disabled={busy} type="checkbox" checked={grants.includes(w.id)} onChange={event => { const enabled=event.target.checked; void action(async () => { await request(`/workspaces/${current}/grants`,'POST',{target_id:w.id,enabled}); await load(); }); }} />{w.title}</label>)}
      {selected?.kind==='project' && <><button disabled={busy} onClick={()=>void action(async()=>setProject({workspace:current,value:await request<ProjectSummary>('/project')}))}>Load project details</button>{project?.workspace===current&&<>
        {project.value.roots.length===0&&<p>No authorized project roots configured.</p>}
        {project.value.roots.map(root=><details key={root.id}><summary>{root.id} · {root.device} · {root.writable?'Writable':'Read only'}</summary><p>{root.git?`${root.git.branch} · ${root.git.commit}`:'Git metadata unavailable'}</p>{root.instructions&&<pre>{root.instructions}</pre>}</details>)}
        <p>Tasks {project.value.tasks.length} · Decisions {project.value.decisions.length}</p>
      </>}</>}
    </>}
    {status && <p>Archive {status.configured ? 'configured' : 'disabled'} · Pending {status.outbox.pending} · Conflicts {status.outbox.conflicts}</p>}
    {error && <p role="alert">{error}</p>}
  </section>;
}
