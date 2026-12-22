import { Children, isValidElement, useState, type ReactNode } from 'react';
import Markdown from 'react-markdown';
import { api, type ServerConnection, type ToolRequest, type Turn } from './chat';

export function ChatMarkdown({ text }: { text: string }) {
  return <Markdown skipHtml disallowedElements={['img']} urlTransform={url => /^https?:\/\//i.test(url) ? url : ''} components={{
    pre: ({ children }) => <CodeBlock>{children}</CodeBlock>,
    a: ({ children, href }) => href ? <a href={href} target="_blank" rel="noopener noreferrer">{children}</a> : <span>{children}</span>,
  }}>{text}</Markdown>;
}

function CodeBlock({ children }: { children: ReactNode }) {
  const [notice, setNotice] = useState('');
  const child=Children.toArray(children)[0];
  const value = isValidElement<{ children?: ReactNode }>(child) && typeof child.props.children === 'string' ? child.props.children : '';
  async function copy(){try{await navigator.clipboard.writeText(value);setNotice('Copied');}catch{setNotice('Clipboard unavailable');}}
  return <div><button type="button" disabled={!value} onClick={() => void copy()}>Copy code</button> <small>{notice}</small><pre>{children}</pre></div>;
}

export function TurnActivity({ id, live, connection }: { id: string; live?: Turn; connection: ServerConnection }) {
  const [saved, setSaved] = useState<Turn>();
  const [proposal, setProposal] = useState<ToolRequest>();
  const [notice, setNotice] = useState('');
  const turn = live ?? saved;
  const canDecide = !connection.token && /^http:\/\/(127\.0\.0\.1|localhost|\[::1\]):\d+$/.test(connection.origin);
  const pending = turn?.status === 'partial' ? turn.activities?.filter(entry => entry.kind === 'permission' && entry.status === 'pending' && !turn.activities?.some(next => next.id > entry.id && next.reference === entry.reference && next.kind === 'permission')) : [];
  async function decide(approve: boolean) {
    if (!proposal) return;
    try { await api(`/tool-requests/${proposal.id}`, 'POST', { approve, digest: proposal.digest, nonce: proposal.nonce }, undefined, connection); setProposal(undefined); setNotice(approve ? 'Approved' : 'Denied'); }
    catch { setNotice('The request is no longer available.'); }
  }
  return <>
    <details open={pending?.length ? true : undefined} onToggle={event => {
      if (event.currentTarget.open && !live) void api<Turn>(`/turns/${id}`, 'GET', undefined, undefined, connection).then(setSaved).catch(() => setNotice('Activity unavailable.'));
    }}><summary>Core activity{pending?.length ? ' · permission required' : ''}</summary>
      {turn?.activities?.map(entry => <small key={entry.id} style={{display:'block'}}>{entry.kind} · {entry.status}</small>)}
      {pending?.map(entry => canDecide ? <button type="button" key={entry.id} onClick={() => void api<ToolRequest>(`/tool-requests/${entry.reference}`, 'GET', undefined, undefined, connection).then(setProposal).catch(() => setNotice('Permission request unavailable.'))}>Review permission</button> : <small key={entry.id}>Review permission on the Core device.</small>)}
      {proposal && turn?.status === 'partial' && pending?.some(entry => entry.reference === proposal.id) && <div><strong>{proposal.name}</strong><pre>{JSON.stringify(proposal.arguments, null, 2)}</pre><button type="button" onClick={() => void decide(true)}>Approve once</button> <button type="button" onClick={() => void decide(false)}>Deny</button></div>}
      {notice && <small role="status">{notice}</small>}
    </details>
    {live?.reasoning && <details><summary>Provider reasoning</summary><pre style={{whiteSpace:'pre-wrap'}}>{live.reasoning}</pre></details>}
  </>;
}
