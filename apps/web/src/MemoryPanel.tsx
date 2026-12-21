import { useState } from 'react';
import { api, type ServerConnection } from './chat';

interface Source { kind: string; conversation_id: string | null; message_id: string | null }
interface Memory { id: string; text: string; state: 'candidate' | 'active' | 'disabled'; pinned: boolean; version: number; sources: Source[]; scope_id?: string }
interface Catalog { enabled: boolean; semantic_configured: boolean; items: Memory[] }

export default function MemoryPanel({ online, connection }: { online: boolean; connection: ServerConnection }) {
  const [catalog, setCatalog] = useState<Catalog | null>(null);
  const [query, setQuery] = useState('');
  const [draft, setDraft] = useState('');
  const [editing, setEditing] = useState<Memory | null>(null);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState('');
  const request = <T,>(path: string, method = 'GET', body?: unknown) => api<T>(path, method, body, undefined, connection);
  const scope=connection.workspace==='global'?'global-user':!connection.workspace||connection.workspace==='personal'?'personal-assistant':connection.workspace;
  async function load() { setCatalog(await request<Catalog>('/memory')); }
  async function action(job: () => Promise<void>) {
    setBusy(true); setMessage('');
    try { await job(); } catch (error) { setMessage(error instanceof Error ? error.message : 'Memory request failed.'); }
    finally { setBusy(false); }
  }
  async function update(item: Memory, change: Partial<Memory>) {
    const updated = { ...item, ...change };
    await request(`/memory/${item.id}`, 'POST', { text: updated.text, state: updated.state, pinned: updated.pinned, version: item.version });
    setEditing(null); await load();
  }
  return <details className="memory-panel">
    <summary>Memories</summary>
    <div className="chat-toolbar">
      <button disabled={!online || busy} onClick={() => void action(load)}>Load memories</button>
      {catalog && <button disabled={!online || busy} onClick={() => void action(async () => { await request('/memory/settings', 'POST', { enabled: !catalog.enabled }); await load(); })}>{catalog.enabled ? 'Disable automatic recall' : 'Enable automatic recall'}</button>}
      {catalog?.semantic_configured && <button disabled={!online || busy} onClick={() => void action(async () => { const result = await request<{ indexed: number; pending: boolean }>('/memory/reindex', 'POST', {}); setMessage(`Indexed ${result.indexed}. ${result.pending ? 'More entries pending.' : 'Index up to date.'}`); })}>Index next batch</button>}
    </div>
    <form onSubmit={event => { event.preventDefault(); void action(async () => { await request('/memory', 'POST', { text: draft }); setDraft(''); await load(); }); }}>
      <label>New memory <input value={draft} maxLength={2000} onChange={event => setDraft(event.target.value)} /></label>
      <button disabled={!online || busy || !draft.trim()}>Save memory</button>
    </form>
    <form onSubmit={event => { event.preventDefault(); void action(async () => { const items = await request<Memory[]>('/memory/search', 'POST', { query }); setCatalog(previous => ({ enabled: previous?.enabled ?? true, semantic_configured: previous?.semantic_configured ?? false, items })); }); }}>
      <label>Search memories <input value={query} onChange={event => setQuery(event.target.value)} maxLength={4000} /></label>
      <button disabled={!online || busy || !query.trim()}>Search memories</button>
    </form>
    {message && <p role="status">{message}</p>}
    {catalog?.items.map(item => <article className="message" key={item.id}>
      {editing?.id === item.id ? <><textarea aria-label="Edit memory" value={editing.text} maxLength={2000} onChange={event => setEditing({ ...editing, text: event.target.value })} /><button disabled={busy} onClick={() => void action(() => update(item, { text: editing.text }))}>Save edit</button><button onClick={() => setEditing(null)}>Cancel edit</button></> : <p>{item.text}</p>}
      <small>{item.state} · revision {item.version}{item.pinned ? ' · pinned' : ''}</small>
      <small>{item.id}</small>
      {item.sources.map((source, index) => <small key={index} className="memory-source">{source.kind === 'manual' ? 'Manually entered' : `Conversation ${source.conversation_id}, message ${source.message_id}`}</small>)}
      {item.scope_id && item.scope_id!==scope ? <small>Shared memory · read-only</small> : <div className="chat-toolbar">
        <button disabled={!online || busy} onClick={() => setEditing(item)}>Edit</button>
        <button disabled={!online || busy} onClick={() => void action(() => update(item, { state: item.state === 'active' ? 'disabled' : 'active' }))}>{item.state === 'candidate' ? 'Approve' : item.state === 'active' ? 'Disable' : 'Enable'}</button>
        <button disabled={!online || busy} onClick={() => void action(() => update(item, { pinned: !item.pinned }))}>{item.pinned ? 'Unpin' : 'Pin'}</button>
        <button disabled={!online || busy} onClick={() => { if (window.confirm('Delete this memory and its revisions? Original conversation history is retained.')) void action(async () => { await request(`/memory/${item.id}`, 'DELETE'); await load(); }); }}>Delete memory</button>
      </div>}
    </article>)}
  </details>;
}
