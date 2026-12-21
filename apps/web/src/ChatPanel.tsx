import { useCallback, useEffect, useRef, useState } from 'react';
import { api as requestApi, errorText, generationLabel, turnStream, usageLabel, type ServerConnection, type Conversation, type Model, type Message, type NewTurn, type Page, type Turn } from './chat';
import ModelSettings from './ModelSettings';

type MemoryDiagnostic = { decision: string; hits: number; references?: { id: string; version: number }[] };

export default function ChatPanel({ online, connection }: { online: boolean; connection: ServerConnection }) {
  const api = useCallback(<T,>(path: string, method = 'GET', body?: unknown, signal?: AbortSignal) => requestApi<T>(path, method, body, signal, connection), [connection]);
  const [conversations, setConversations] = useState<Conversation[]>([]);
  const [models, setModels] = useState<Model[]>([]);
  const [selected, setSelected] = useState('');
  const [profile, setProfile] = useState('');
  const [title, setTitle] = useState('');
  const [draft, setDraft] = useState('');
  const [messages, setMessages] = useState<Message[]>([]);
  const [before, setBefore] = useState<number | null>(null);
  const [live, setLive] = useState<Turn | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const [streamId, setStreamId] = useState('');
  const [diagnostics, setDiagnostics] = useState<Record<string, MemoryDiagnostic | null>>({});
  const request = useRef<{ conversation: string; input: NewTurn } | null>(null);
  const current = useRef(selected);
  const scroll = useRef<HTMLDivElement | null>(null);

  function report(error: unknown) {
    setError(error instanceof Error ? error.message : 'The Core is unavailable.');
  }

  async function catalog(signal?: AbortSignal) {
    const [items, profiles] = await Promise.all([
      api<Conversation[]>('/conversations', 'GET', undefined, signal),
      api<Model[]>('/models', 'GET', undefined, signal),
    ]);
    setConversations(items); setModels(profiles);
    setProfile(value => value || profiles.find(p => p.capabilities.available)?.id || profiles[0]?.id || '');
  }

  async function history(id: string, signal?: AbortSignal) {
    const page = await api<Page>(`/conversations/${id}/messages`, 'GET', undefined, signal);
    if (current.current !== id || signal?.aborted) return;
    setMessages(page.messages); setBefore(page.next_before);
    const partial = [...page.messages].reverse().find(m => m.status === 'partial' && m.turn_id);
    setStreamId(partial?.turn_id ?? '');
    if (!partial) setLive(null);
  }

  useEffect(() => {
    if (!online || !streamId || !selected) return;
    const conversation = selected;
    const stream = turnStream(streamId, connection);
    const snapshot = (event: MessageEvent<string>) => {
      if (current.current === conversation) setLive(JSON.parse(event.data) as Turn);
    };
    stream.addEventListener('turn.snapshot', snapshot);
    stream.addEventListener('turn.delta', (event: MessageEvent<string>) => {
      if (current.current !== conversation) return;
      const delta = JSON.parse(event.data) as { id: string; text: string };
      setLive(previous => previous?.id === delta.id ? { ...previous, phase:'streaming', text: previous.text + delta.text } : previous);
    });
    const terminal = (event: MessageEvent<string>) => {
      stream.close();
      if (current.current !== conversation) return;
      const turn = JSON.parse(event.data) as Turn;
      setLive(turn);
      if (turn.status === 'failed') setError(errorText(turn.error));
      setStreamId('');
      void api<Page>(`/conversations/${conversation}/messages`).then(page => {
        if (current.current === conversation) {
          setMessages(page.messages); setBefore(page.next_before); setLive(null);
        }
      }).catch(report);
    };
    for (const name of ['turn.completed', 'turn.cancelled', 'turn.failed']) stream.addEventListener(name, terminal);
    stream.onerror = () => {
      stream.close();
      if (current.current === conversation) {
        setError('Streaming connection lost. Refresh the conversation to reconnect.');
        setStreamId('');
      }
    };
    return () => stream.close();
  }, [streamId, selected, online, connection, api]);

  useEffect(() => {
    if (!online) return;
    const controller = new AbortController();
    void Promise.all([
      api<Conversation[]>('/conversations', 'GET', undefined, controller.signal),
      api<Model[]>('/models', 'GET', undefined, controller.signal),
    ]).then(([items, profiles]) => {
      if (controller.signal.aborted) return;
      setConversations(items); setModels(profiles);
      setProfile(value => value || profiles.find(p => p.capabilities.available)?.id || profiles[0]?.id || '');
    }).catch(e => { if (!controller.signal.aborted) report(e); });
    return () => controller.abort();
  }, [online, api]);

  useEffect(() => {
    current.current = selected;
    if (!selected || !online) return;
    const controller = new AbortController();
    void api<Page>(`/conversations/${selected}/messages`, 'GET', undefined, controller.signal).then(page => {
      if (controller.signal.aborted || current.current !== selected) return;
      setMessages(page.messages); setBefore(page.next_before);
      const partial = [...page.messages].reverse().find(m => m.status === 'partial' && m.turn_id);
      setStreamId(partial?.turn_id ?? '');
      if (!partial) setLive(null);
    }).catch(e => { if (!controller.signal.aborted) report(e); });
    return () => controller.abort();
  }, [selected, online, api]);

  useEffect(() => { if (live) scroll.current?.scrollTo({ top: scroll.current.scrollHeight }); }, [live]);

  function select(id: string) {
    const conversation = conversations.find(c => c.id === id);
    current.current = id; setSelected(id); setMessages([]); setLive(null); setStreamId(''); setError('');
    if (conversation) setProfile(conversation.profile_id);
  }

  async function create() {
    setBusy(true); setError('');
    try {
      const created = await api<Conversation>('/conversations', 'POST', { title: title.trim() || 'New conversation', profile_id: profile });
      setConversations(items => [created, ...items]); setTitle(''); select(created.id);
    } catch (e) { report(e); } finally { setBusy(false); }
  }

  async function send(retryOf?: string) {
    if (busy || !selected || !profile || (!retryOf && !draft.trim())) return;
    const conversation = selected;
    let input = request.current?.input;
    if (!input || request.current?.conversation !== conversation || input.text !== (retryOf ? '' : draft) || input.profile_id !== profile || input.retry_of !== retryOf) {
      input = { client_message_id: crypto.randomUUID(), profile_id: profile, text: retryOf ? '' : draft, ...(retryOf ? { retry_of: retryOf } : {}) };
      request.current = { conversation, input };
    }
    setBusy(true); setError('');
    try {
      const turn = await api<Turn>(`/conversations/${conversation}/turns`, 'POST', input);
      request.current = null;
      if (current.current !== conversation) return;
      if (!retryOf) setDraft('');
      setLive(turn);
      await history(conversation);
    } catch (e) { report(e); } finally { setBusy(false); }
  }

  async function remove() {
    if (!selected || !window.confirm('Remove this conversation from the list?')) return;
    setBusy(true); setError('');
    try {
      await api<void>(`/conversations/${selected}`, 'DELETE');
      setConversations(items => items.filter(c => c.id !== selected)); select('');
    } catch (e) { report(e); } finally { setBusy(false); }
  }

  async function older() {
    if (before === null) return;
    const id = selected;
    try {
      const page = await api<Page>(`/conversations/${id}/messages?before=${before}`);
      if (current.current === id) { setMessages(items => [...page.messages, ...items]); setBefore(page.next_before); }
    } catch(e) { report(e); }
  }

  const partial = live?.status === 'partial' ? live.id : [...messages].reverse().find(m => m.status === 'partial')?.turn_id;
  const last = messages.at(-1);
  const available = models.find(p => p.id === profile)?.capabilities.available;
  return (
    <section className="chat-panel" aria-label="Chat">
      <div className="chat-sidebar">
        <h2>Conversations</h2>
        <input aria-label="Conversation title" value={title} onChange={e => setTitle(e.target.value)} placeholder="New conversation" maxLength={100} />
        <button disabled={!online || busy || !profile} onClick={() => void create()}>New conversation</button>
        <nav aria-label="Conversation list">
          {conversations.map(c => <button key={c.id} aria-pressed={selected === c.id} disabled={busy} onClick={() => select(c.id)}>{c.title}</button>)}
        </nav>
      </div>
      <div className="chat-main">
        <div className="chat-toolbar">
          <label>Model profile <select aria-label="Model profile" value={profile} disabled={busy || !!partial} onChange={e => setProfile(e.target.value)}>
            {!models.length && <option value="">No profiles</option>}
            {models.map(m => <option key={m.id} value={m.id}>{m.label} · {m.model}{m.capabilities.available ? '' : ` (${m.error === 'provider_offline' ? 'provider offline' : 'model unavailable'})`}</option>)}
          </select></label>
          <button disabled={!online || busy} onClick={() => void catalog().catch(report)}>Refresh models</button>
          <button disabled={!online || !selected || busy || !!partial} onClick={() => void remove()}>Remove</button>
        </div>
        {/^http:\/\/(127\.0\.0\.1|localhost|\[::1\]):\d+$/.test(connection.origin) && <ModelSettings connection={connection} models={models} online={online} refresh={catalog} />}
        {error && <p className="chat-error" role="alert">{error}</p>}
        {!selected && <p>Select or create a conversation.</p>}
        {selected && <>
          <div className="chat-history" ref={scroll} aria-label="Conversation history">
            {before !== null && <button onClick={() => void older()}>Load older</button>}
            {messages.map(m => <article key={m.id} className={'message ' + m.role}><strong>{m.role === 'user' ? 'You' : 'Xanode'}</strong>
              <p>{live?.assistant_message_id === m.id ? live.text : m.text}</p>
              {usageLabel((live?.assistant_message_id === m.id ? live.usage : undefined) ?? m.usage) && <small>Tokens · {usageLabel((live?.assistant_message_id === m.id ? live.usage : undefined) ?? m.usage)}</small>}
              {m.role === 'assistant' && m.status !== 'partial' && m.turn_id && <details onToggle={event => {
                const id = m.turn_id!;
                if (event.currentTarget.open && diagnostics[id] == null) {
                  void api<MemoryDiagnostic>(`/turns/${id}/memory`).then(value => setDiagnostics(previous => ({ ...previous, [id]: value }))).catch(() => setDiagnostics(previous => ({ ...previous, [id]: null })));
                }
              }}><summary>Memory retrieval (Core)</summary>
                {diagnostics[m.turn_id] ? <><small>{diagnostics[m.turn_id]!.decision} · {diagnostics[m.turn_id]!.hits} references</small>
                  {diagnostics[m.turn_id]!.references?.map(reference => <div key={reference.id}><small>{reference.id} · revision {reference.version}</small></div>)}</> : <small>{m.turn_id in diagnostics ? 'Unavailable' : 'Loading'}</small>}
              </details>}
              {m.status !== 'committed' && <small>{live?.assistant_message_id === m.id ? generationLabel(live.phase ?? live.status) : m.status === 'partial' ? generationLabel() : m.error ? errorText(m.error) : m.status}</small>}
            </article>)}
          </div>
          {last?.turn_id && (last.status === 'failed' || last.status === 'cancelled') && !partial && <button disabled={!online || busy} onClick={() => void send(last.turn_id ?? undefined)}>Retry last turn</button>}
          <div className="chat-toolbar">
            <button disabled={!online || busy} onClick={() => void history(selected).catch(report)}>Refresh conversation</button>
            {partial && <button disabled={!online} onClick={() => void api<Turn>(`/turns/${partial}/cancel`, 'POST', {}).catch(report)}>Stop</button>}
          </div>
          <form onSubmit={e => { e.preventDefault(); void send(); }}>
            <textarea aria-label="Message" value={draft} onChange={e => setDraft(e.target.value)} placeholder="Message Xanode" rows={3} maxLength={16000} />
            <button type="submit" disabled={!online || available === false || busy || !!partial || !draft.trim()}>Send</button>
          </form>
          {available === false && <small>Model unavailable. Check the provider or select another profile.</small>}
        </>}
      </div>
    </section>
  );
}
