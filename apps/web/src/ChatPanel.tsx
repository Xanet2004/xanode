import { useCallback, useEffect, useRef, useState } from 'react';
import { api as requestApi, errorText, generationLabel, turnStream, usageLabel, type ServerConnection, type Conversation, type Model, type Message, type NewTurn, type Page, type Turn, type Attachment, type Workspace } from './chat';
import ModelSettings from './ModelSettings';
import VoicePanel from './VoicePanel';
import AgentPanel from './AgentPanel';
import { ChatMarkdown, TurnActivity } from './ChatResponse';

type MemoryDiagnostic = { decision: string; hits: number; references?: { id: string; version: number }[] };
type DraftAttachment = Attachment & { preview?: string };
const MAX_FILE_BYTES=6*1024*1024;
const MAX_TEXT_BYTES=128*1024;
function fileData(file: File):Promise<string>{
  const image=['image/png','image/jpeg','image/webp'].includes(file.type);
  if(file.size>(image?MAX_FILE_BYTES:MAX_TEXT_BYTES)) return Promise.reject(new Error(image?'Image exceeds 6 MiB.':'Text file exceeds 128 KiB.'));
  return new Promise((resolve,reject)=>{const reader=new FileReader();reader.onload=()=>resolve(String(reader.result).split(',')[1]);reader.onerror=()=>reject(new Error('Unable to read attachment.'));reader.readAsDataURL(file);});
}
function textPreview(data:string):string{try{if(data.length>MAX_TEXT_BYTES*2)return 'File preview exceeds limits.';return new TextDecoder('utf-8',{fatal:true}).decode(Uint8Array.from(atob(data),char=>char.charCodeAt(0)));}catch{return 'File preview unavailable.';}}

export default function ChatPanel({ online, connection, workspaces, setWorkspaces, selectWorkspace }: { online: boolean; connection: ServerConnection; workspaces: Workspace[]; setWorkspaces: (items: Workspace[]) => void; selectWorkspace: (id: string) => void }) {
  const api = useCallback(<T,>(path: string, method = 'GET', body?: unknown, signal?: AbortSignal) => requestApi<T>(path, method, body, signal, connection), [connection]);
  const [conversations, setConversations] = useState<Conversation[]>([]);
  const [models, setModels] = useState<Model[]>([]);
  const [selected, setSelected] = useState('');
  const [profile, setProfile] = useState('');
  const [title, setTitle] = useState('');
  const [draft, setDraft] = useState('');
  const [sendShortcut,setSendShortcut]=useState(()=>{try{const value=localStorage.getItem('xanode.sendShortcut');return ['enter','shift-enter','ctrl-enter'].includes(value??'')?value!:'ctrl-enter';}catch{return 'ctrl-enter';}});
  const [attachments,setAttachments]=useState<DraftAttachment[]>([]);
  const [attachmentsReady,setAttachmentsReady]=useState(false);
  const [historyPreview,setHistoryPreview]=useState<{id:string;data:string}|null>(null);
  const [messages, setMessages] = useState<Message[]>([]);
  const [before, setBefore] = useState<number | null>(null);
  const [live, setLive] = useState<Turn | null>(null);
  const [busy, setBusy] = useState(false);
  const [voiceActive,setVoiceActive]=useState(false);
  const [agentRunning,setAgentRunning]=useState(false);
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
    if (!partial) {
      setLive(null);
      const last=page.messages.at(-1);
      if(last?.status==='failed')setError(errorText(last.error??null));
    }
  }
  const drafts=useCallback(async(id:string,signal?:AbortSignal)=>{
    const items=await api<Attachment[]>(`/conversations/${id}/attachments`,'GET',undefined,signal);
    const result:DraftAttachment[]=[];
    for (const item of items) {
      if(item.filename){result.push(item);continue;}
      const {data}=await api<{data:string}>(`/conversations/${id}/attachments/${item.id}`,'GET',undefined,signal);
      result.push({...item,preview:data});
    }
    if(current.current===id && !signal?.aborted) {setAttachments(result);setAttachmentsReady(true);}
  },[api]);
  async function addAttachments(files:File[]) {
    if(files.length===0)return;
    if(busy || !attachmentsReady || !selected || !online || live?.status==='partial'){setError('Wait until the conversation is ready before attaching files.');return;}
    if(attachments.length+files.length>4){setError('Attach at most four files per message.');return;}
    const id=selected;setBusy(true);setAttachmentsReady(false);setError('');
    try {for(const file of files){await api(`/conversations/${id}/attachments`,'POST',{mime:file.type||'application/octet-stream',filename:file.name,data:await fileData(file)});}}
    catch(e){report(e);} finally { try{await drafts(id);}catch(e){report(e);}setBusy(false); }
  }
  async function removeAttachment(id:string) {
    setBusy(true);setAttachmentsReady(false);setError('');const conversation=selected;
    try{await api(`/conversations/${conversation}/attachments/${id}`,'DELETE');await drafts(conversation);}catch(e){report(e);}finally{setBusy(false);}
  }
  async function viewAttachment(id:string){
    const conversation=selected;try{const {data}=await api<{data:string}>(`/conversations/${conversation}/attachments/${id}`);if(current.current===conversation)setHistoryPreview({id,data});}catch(e){report(e);}
  }
  async function reuseAttachment(id:string){
    const conversation=selected;setBusy(true);setAttachmentsReady(false);setError('');
    try {await api(`/conversations/${conversation}/attachments/${id}/reuse`,'POST',{});await drafts(conversation);}catch(e){report(e);}finally{setBusy(false);}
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
          setMessages(page.messages); setBefore(page.next_before);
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
    void drafts(selected,controller.signal).catch(e=>{if(!controller.signal.aborted) report(e);});
    void api<Page>(`/conversations/${selected}/messages`, 'GET', undefined, controller.signal).then(page => {
      if (controller.signal.aborted || current.current !== selected) return;
      setMessages(page.messages); setBefore(page.next_before);
      const partial = [...page.messages].reverse().find(m => m.status === 'partial' && m.turn_id);
      setStreamId(partial?.turn_id ?? '');
      if (!partial) setLive(null);
    }).catch(e => { if (!controller.signal.aborted) report(e); });
    return () => controller.abort();
  }, [selected, online, api, drafts]);

  useEffect(() => { if (live) scroll.current?.scrollTo({ top: scroll.current.scrollHeight }); }, [live]);

  function select(id: string) {
    if(current.current===id)return;
    const conversation = conversations.find(c => c.id === id);
    current.current = id; setSelected(id); setMessages([]); setLive(null); setStreamId(''); setError('');setAttachments([]);setAttachmentsReady(false);setHistoryPreview(null);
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
    if (busy || voiceActive || agentRunning || !selected || !profile || (!retryOf && (!attachmentsReady || (!draft.trim() && !attachments.length)))) return;
    const conversation = selected;
    let input = request.current?.input;
    const attachmentIds=retryOf?[]:attachments.map(image=>image.id);
    if (!input || request.current?.conversation !== conversation || input.text !== (retryOf ? '' : draft) || input.profile_id !== profile || input.retry_of !== retryOf || JSON.stringify(input.attachment_ids??[])!==JSON.stringify(attachmentIds)) {
      input = { client_message_id: crypto.randomUUID(), profile_id: profile, text: retryOf ? '' : draft, ...(retryOf ? { retry_of: retryOf } : {}), attachment_ids:attachmentIds };
      request.current = { conversation, input };
    }
    setBusy(true); setError('');
    try {
      const turn = await api<Turn>(`/conversations/${conversation}/turns`, 'POST', input);
      request.current = null;
      if (current.current !== conversation) return;
      if (!retryOf) {setDraft('');setAttachments([]);}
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
        {!connection.token && /^http:\/\/(127\.0\.0\.1|localhost|\[::1\]):\d+$/.test(connection.origin) && <details open={workspaces.length ? true : undefined}>
          <summary>Projects</summary>
          <button disabled={!online || busy || !!partial} onClick={() => void api<Workspace[]>('/workspaces').then(setWorkspaces).catch(report)}>Load projects</button>
          <nav aria-label="Project navigation" className="project-navigation">
            {workspaces.filter(w => !w.archived && (w.kind === 'project' || w.kind === 'personal')).map(w => <button key={w.id} disabled={!online || busy || !!partial} aria-pressed={(connection.workspace || 'personal') === w.id} style={{borderLeft: w.color ? `4px solid ${w.color}` : undefined}} onClick={() => selectWorkspace(w.id)}>{w.icon ? `${w.icon} ` : ''}{w.title}</button>)}
          </nav>
        </details>}
        <h2>Conversations</h2>
        <input aria-label="Conversation title" value={title} onChange={e => setTitle(e.target.value)} placeholder="New conversation" maxLength={100} />
        <button disabled={!online || busy || !profile} onClick={() => void create()}>New conversation</button>
        <nav aria-label="Conversation list">
          {conversations.map(c => <button key={c.id} aria-pressed={selected === c.id} disabled={busy} onClick={() => select(c.id)}>{c.title}</button>)}
        </nav>
      </div>
      <div className="chat-main">
        <div className="chat-toolbar">
          <label>Model profile <select aria-label="Model profile" value={profile} disabled={busy || !!partial || voiceActive} onChange={e => setProfile(e.target.value)}>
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
          {!connection.token && /^http:\/\/(127\.0\.0\.1|localhost|\[::1\]):\d+$/.test(connection.origin) && <VoicePanel key={`${selected}:${profile}`} connection={connection} conversation={selected} profile={profile} enabled={online&&!busy&&!partial&&!!profile} onActiveChange={setVoiceActive} onHistoryChanged={()=>void history(selected).catch(report)}/>}
          {online && !connection.token && connection.origin.startsWith('http://') && <AgentPanel key={`${connection.workspace}:${selected}`} conversation={selected} profile={profile} connection={connection} enabled={!busy&&!partial&&!voiceActive} onRunning={setAgentRunning} onHistory={()=>void history(selected).catch(report)}/>}
          <div className="chat-history" ref={scroll} aria-label="Conversation history">
            {before !== null && <button onClick={() => void older()}>Load older</button>}
            {messages.map(m => <article key={m.id} className={'message ' + m.role}><strong>{m.role === 'user' ? 'You' : 'Xanode'}</strong>
              {m.role === 'assistant' ? <ChatMarkdown text={live?.assistant_message_id === m.id ? live.text : m.text}/> : <p>{m.text}</p>}
              {m.role === 'assistant' && m.turn_id && <TurnActivity key={`${connection.workspace ?? 'personal'}:${m.turn_id}`} id={m.turn_id} live={live?.assistant_message_id === m.id ? live : undefined} connection={connection}/>}
              {m.attachments?.map(attachment=><div key={attachment.id}><small>{attachment.filename?`${attachment.filename} · ${attachment.bytes} bytes`:`${attachment.mime} · ${attachment.width} × ${attachment.height}`}</small> <button type="button" onClick={()=>void viewAttachment(attachment.id)}>{attachment.filename?'View file':'View image'}</button><button type="button" disabled={!online||busy||!!partial||!attachmentsReady} onClick={()=>void reuseAttachment(attachment.id)}>{attachment.filename?'Attach file again':'Reanalyze image'}</button>{historyPreview?.id===attachment.id&&(attachment.filename?<pre>{textPreview(historyPreview.data)}</pre>:<img className="attachment-preview" alt="Conversation attachment" src={`data:image/png;base64,${historyPreview.data}`}/>)}</div>)}
              {(live?.assistant_message_id===m.id?live.inference_profile_id:m.inference_profile_id)&&<small>Vision profile · {live?.assistant_message_id===m.id?live.inference_profile_id:m.inference_profile_id}</small>}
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
          {last?.turn_id && (last.status === 'failed' || last.status === 'cancelled') && !partial && <button disabled={!online || busy || voiceActive} onClick={() => void send(last.turn_id ?? undefined)}>Retry last turn</button>}
          <div className="chat-toolbar">
            <button disabled={!online || busy} onClick={() => void history(selected).catch(report)}>Refresh conversation</button>
            {partial && <button disabled={!online} onClick={() => void api<Turn>(`/turns/${partial}/cancel`, 'POST', {}).catch(report)}>Stop</button>}
          </div>
          <form onSubmit={e => { e.preventDefault(); void send(); }} onDragOver={e=>e.preventDefault()} onDrop={e=>{e.preventDefault();if(partial)setError('Wait until the current response finishes before attaching files.');else void addAttachments(Array.from(e.dataTransfer.files));}}>
            <label>Attach files or images <input type="file" accept="image/png,image/jpeg,image/webp,text/*,.md,.rs,.py,.js,.jsx,.ts,.tsx,.json,.toml,.yaml,.yml,.sql,.sh,.ps1,.c,.cpp,.h,.java,.kt,.cs,.go" multiple disabled={!online||busy||!!partial||!attachmentsReady} onChange={e=>{const files=Array.from(e.target.files??[]);e.target.value='';void addAttachments(files);}}/></label>
            {!attachmentsReady&&<button type="button" disabled={!online||busy} onClick={()=>void drafts(selected).catch(report)}>Reload attachments</button>}
            <small>{models.find(m=>m.id===profile)?.capabilities.vision===true?'Vision supported':'Vision model or configured delegate required for images'}</small>
            {attachments.map(image=><div key={image.id} className="attachment-draft">{image.filename?<small>{image.filename} · {image.bytes} bytes</small>:<><img className="attachment-preview" alt="Draft image" src={`data:image/png;base64,${image.preview}`}/><small>{image.width} × {image.height}</small></>}<button type="button" disabled={busy||!!partial} onClick={()=>void removeAttachment(image.id)}>{image.filename?'Remove file':'Remove image'}</button></div>)}
            <label>Send shortcut <select value={sendShortcut} onChange={e=>{setSendShortcut(e.target.value);try{localStorage.setItem('xanode.sendShortcut',e.target.value);}catch{/* preference stays in memory */}}}><option value="enter">Enter</option><option value="shift-enter">Shift+Enter</option><option value="ctrl-enter">Ctrl+Enter</option></select></label>
            <textarea aria-label="Message" value={draft} onChange={e => setDraft(e.target.value)} onKeyDown={e=>{if(e.key==='Enter'&&!e.nativeEvent.isComposing&&!e.altKey&&!e.metaKey&&((sendShortcut==='enter'&&!e.shiftKey&&!e.ctrlKey)||(sendShortcut==='shift-enter'&&e.shiftKey&&!e.ctrlKey)||(sendShortcut==='ctrl-enter'&&e.ctrlKey&&!e.shiftKey))){e.preventDefault();if(online&&!partial&&available!==false)void send();}}} onPaste={e=>{const files=Array.from(e.clipboardData.files);if(files.length){e.preventDefault();if(partial)setError('Wait until the current response finishes before attaching files.');else void addAttachments(files);}}} placeholder="Message Xanode" rows={3} maxLength={16000} />
            <button type="submit" disabled={!online || available === false || busy || voiceActive || agentRunning || !!partial || !attachmentsReady || (!draft.trim()&&!attachments.length)}>Send</button>
          </form>
          {available === false && <small>Model unavailable. Check the provider or select another profile.</small>}
        </>}
      </div>
    </section>
  );
}
