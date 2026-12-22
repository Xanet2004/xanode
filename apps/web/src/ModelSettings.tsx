import { useState } from 'react';
import { api, errorText, type Model, type ServerConnection } from './chat';

interface Discovery { enabled:boolean; ollama_endpoint:string; strata_endpoint:string }
interface Profile { id:string; label:string; kind:string; endpoint:string; context_tokens:number; max_output_tokens:number; reasoning:boolean|string|null; show_reasoning?:boolean; worker:boolean }
interface Settings { discovery:Discovery; profiles:Profile[] }
interface Report { provider:string; available:boolean; models?:number; error?:string }

export default function ModelSettings({connection,models,online,refresh}:{connection:ServerConnection;models:Model[];online:boolean;refresh:()=>Promise<void>}){
  const [settings,setSettings]=useState<Settings|null>(null);
  const [id,setId]=useState('');const [busy,setBusy]=useState(false);const [message,setMessage]=useState('');
  const request=<T,>(path:string,method='GET',body?:unknown)=>api<T>(path,method,body,undefined,connection);
  async function load(){const value=await request<Settings>('/settings/providers');setSettings(value);setId(old=>value.profiles.some(p=>p.id===old)?old:value.profiles[0]?.id??'');}
  async function action(job:()=>Promise<void>){setBusy(true);setMessage('');try{await job();}catch(e){setMessage(e instanceof Error?e.message:'Settings request failed.');}finally{setBusy(false);}}
  const profile=settings?.profiles.find(p=>p.id===id);
  function change(patch:Partial<Profile>){setSettings(old=>old?{...old,profiles:old.profiles.map(p=>p.id===id?{...p,...patch}:p)}:null);}
  function discovery(patch:Partial<Discovery>){setSettings(old=>old?{...old,discovery:{...old.discovery,...patch}}:null);}
  const options=models.find(m=>m.id===id)?.capabilities.reasoning_options??[];
  const capabilities=models.find(m=>m.id===id)?.capabilities;
  return <details className="memory-panel"><summary>Model settings</summary>
    <button disabled={!online||busy} onClick={()=>void action(load)}>Load model settings</button>
    {settings&&<><label><input type="checkbox" checked={settings.discovery.enabled} onChange={e=>discovery({enabled:e.target.checked})}/> Discover local models</label>
      <label>Ollama endpoint<input value={settings.discovery.ollama_endpoint} onChange={e=>discovery({ollama_endpoint:e.target.value})}/></label>
      <label>Strata endpoint<input value={settings.discovery.strata_endpoint} onChange={e=>discovery({strata_endpoint:e.target.value})}/></label>
      <button disabled={busy} onClick={()=>void action(async()=>{const result=await request<Report[]>('/settings/discovery','POST',settings.discovery);await refresh();await load();setMessage(result.map(r=>`${r.provider}: ${r.available?`${r.models} models`:errorText(r.error??null)}`).join(' · ')||'Discovery disabled');})}>Save and discover</button>
      <label>Profile<select value={id} onChange={e=>setId(e.target.value)}>{settings.profiles.map(p=><option key={p.id} value={p.id}>{p.label}</option>)}</select></label>
      {profile&&<><label>Provider endpoint<input disabled={profile.worker||profile.kind==='mock'} value={profile.endpoint} onChange={e=>change({endpoint:e.target.value})}/></label>
        <label>Context tokens<input type="number" min="512" max="262144" value={profile.context_tokens} onChange={e=>change({context_tokens:Number(e.target.value)})}/></label>
        <label>Output tokens<input type="number" min="1" max={Math.max(1,profile.context_tokens-97)} value={profile.max_output_tokens} onChange={e=>change({max_output_tokens:Number(e.target.value)})}/></label>
        {capabilities?.available && <small>Effective limits on last refresh: {capabilities.context_tokens} context{capabilities.max_output_tokens != null ? `, ${capabilities.max_output_tokens} output` : ''} tokens.</small>}
        <small>Suggested output: 4096 for chat, 8192 for thinking. Reduce context for large offloaded models.</small>
        {profile.kind==='ollama'&&<label>Reasoning<select value={JSON.stringify(profile.reasoning)} onChange={e=>change({reasoning:JSON.parse(e.target.value)})}><option value="null">Model default</option>{Array.from(new Set([...options,...(profile.reasoning===null?[]:[profile.reasoning])])).map(option=><option key={JSON.stringify(option)} value={JSON.stringify(option)}>{option===true?'Enabled':option===false?'Disabled':option}</option>)}</select></label>}
        {!profile.worker&&profile.kind!=='mock'&&<label><input type="checkbox" checked={profile.show_reasoning??false} onChange={e=>change({show_reasoning:e.target.checked})}/> Show provider reasoning (temporary)</label>}
        <button disabled={busy} onClick={()=>void action(async()=>{await request(`/settings/profiles/${profile.id}`,'POST',{endpoint:profile.endpoint,context_tokens:profile.context_tokens,max_output_tokens:profile.max_output_tokens,reasoning:profile.reasoning,show_reasoning:profile.show_reasoning??false});await refresh();await load();setMessage('Profile saved.');})}>Save profile</button></>}
    </>}{message&&<p role="alert">{message}</p>}
  </details>;
}
