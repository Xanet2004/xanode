import { Children, isValidElement, useState, type ReactNode } from 'react';
import Markdown from 'react-markdown';
import hljs from 'highlight.js/lib/core';
import rust from 'highlight.js/lib/languages/rust';
import javascript from 'highlight.js/lib/languages/javascript';
import typescript from 'highlight.js/lib/languages/typescript';
import python from 'highlight.js/lib/languages/python';
import json from 'highlight.js/lib/languages/json';
import bash from 'highlight.js/lib/languages/bash';
import sql from 'highlight.js/lib/languages/sql';
import xml from 'highlight.js/lib/languages/xml';
import css from 'highlight.js/lib/languages/css';
import cpp from 'highlight.js/lib/languages/cpp';
import 'highlight.js/styles/github-dark.css';
import { api, type ServerConnection, type ToolRequest, type Turn } from './chat';

for (const [name, grammar] of Object.entries({rust,javascript,typescript,python,json,bash,sql,xml,css,cpp})) hljs.registerLanguage(name, grammar);
hljs.registerAliases('rs', {languageName:'rust'});

export function ChatMarkdown({ text }: { text: string }) {
  return <Markdown skipHtml disallowedElements={['img']} urlTransform={url => /^https?:\/\//i.test(url) ? url : ''} components={{
    pre: ({ children }) => <CodeBlock>{children}</CodeBlock>,
    a: ({ children, href }) => href ? <a href={href} target="_blank" rel="noopener noreferrer">{children}</a> : <span>{children}</span>,
  }}>{text}</Markdown>;
}

function CodeBlock({ children }: { children: ReactNode }) {
  const [notice, setNotice] = useState('');
  const child=Children.toArray(children)[0];
  const value = isValidElement<{ children?: ReactNode; className?: string }>(child) && typeof child.props.children === 'string' ? child.props.children : '';
  const language = isValidElement<{className?:string}>(child) ? /^language-([a-z0-9_+-]+)$/i.exec(child.props.className || '')?.[1] : undefined;
  let highlighted: string | undefined;
  if (language && value.length <= 16384 && hljs.getLanguage(language)) {
    try { highlighted = hljs.highlight(value, {language, ignoreIllegals:true}).value; } catch { /* Preserve plain text on grammar failure. */ }
  }
  async function copy(){try{await navigator.clipboard.writeText(value);setNotice('Copied');}catch{setNotice('Clipboard unavailable');}}
  return <div><button type="button" disabled={!value} onClick={() => void copy()}>Copy code</button> <small>{notice}</small><pre>{highlighted === undefined ? children : <code className="hljs" dangerouslySetInnerHTML={{__html:highlighted}}/>}</pre></div>;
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
