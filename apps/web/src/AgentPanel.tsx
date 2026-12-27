import { useEffect, useRef, useState } from 'react';
import { api, scopedStream, type ServerConnection } from './chat';

type Step = {
  spec: { id: string; title: string; instruction: string; parent?: string | null; dependencies: string[]; required_tool?: string | null };
  state: string; attempts: number; error?: string; turn_id?: string; request_id?: string;
};
type Checkpoint = {
  step_id: string; prompt_tokens?: number; context_tokens?: number; output_tokens?: number;
  compacted: boolean; restored: boolean; completion_reason?: string;
};
type Plan = { elapsed_ms?:number; checkpoint?:Checkpoint; profile_id:string; id: string; title: string; objective: string; revision: number; state: string; steps: Step[]; conversation_id: string };
type Props = { connection: ServerConnection; conversation: string; profile: string; enabled: boolean; onRunning: (value: boolean) => void; onHistory: () => void };

function Tree({ steps, parent }: { steps: Step[]; parent?: string }) {
  return <ul>{steps.filter(step => (step.spec.parent ?? undefined) === parent).map(step => {
    const children = steps.some(other => other.spec.parent === step.spec.id);
    return <li key={step.spec.id}><details open={step.state === 'running'}>
      <summary>{step.spec.title} · {step.state}</summary>
      <small>{step.spec.instruction}</small>
      {!!step.spec.dependencies.length && <div>Requires: {step.spec.dependencies.join(', ')}</div>}
      {step.spec.required_tool && <div>Required tool: {step.spec.required_tool}</div>}
      {!children && !step.spec.required_tool && <div>Text response only</div>}
      {step.error && <div role="status">{step.error}</div>}
      {!!step.attempts && <div>Attempts: {step.attempts}</div>}
      {step.turn_id && <div>Turn: <code>{step.turn_id}</code></div>}
      {step.request_id && <div>Verified receipt: <code>{step.request_id}</code></div>}
      {children && <Tree steps={steps} parent={step.spec.id}/>}
    </details></li>;
  })}</ul>;
}

export default function AgentPanel({connection,conversation,profile,enabled,onRunning,onHistory}:Props) {
  const [plans,setPlans]=useState<Plan[]>([]);
  const [title,setTitle]=useState('');
  const [lines,setLines]=useState('');
  const [attempts,setAttempts]=useState(2);
  const [seconds,setSeconds]=useState(300);
  const [idle,setIdle]=useState(120);
  const [error,setError]=useState('');
  const [busy,setBusy]=useState(false);
  const [refresh,setRefresh]=useState(0);
  const callbacks=useRef({onHistory,onRunning});
  useEffect(()=>{callbacks.current={onHistory,onRunning};},[onHistory,onRunning]);
  const running=plans.some(plan=>plan.state==='running');
  useEffect(()=>{
    callbacks.current.onRunning(running);
    return ()=>callbacks.current.onRunning(false);
  },[running]);
  useEffect(()=>{
    const controller=new AbortController();
    let timer: ReturnType<typeof setTimeout>;
    const streams=new Map<string,ReturnType<typeof scopedStream>>();
    const snapshots=new Map<string,Plan>();
    function accept(plan:Plan) {
      if(controller.signal.aborted || plan.conversation_id!==conversation) return;
      const previous=snapshots.get(plan.id);
      if(previous && previous.revision>=plan.revision)return;
      snapshots.set(plan.id,plan);
      setPlans(items=>[plan,...items.filter(item=>item.id!==plan.id && item.conversation_id===conversation)]);
      if(plan.state==='running'||previous?.state==='running') callbacks.current.onHistory();
      if(plan.state==='running'&&!streams.has(plan.id)) {
        const stream=scopedStream(`/agent/plans/${encodeURIComponent(plan.id)}/stream?after=${plan.revision}`,connection);
        streams.set(plan.id,stream);
        const close=()=>{stream.close();streams.delete(plan.id);};
        stream.addEventListener('plan.revision',event=>{
          const next=(JSON.parse(event.data) as {plan:Plan}).plan;
          if(next.id===plan.id)accept(next);
        });
        stream.addEventListener('plan.idle',close);
        stream.onerror=()=>{close();if(!controller.signal.aborted)setRefresh(value=>value+1);};
      }
    }
    async function discover() {
      try {
        const result=await api<Plan[]>(`/agent/plans?conversation=${encodeURIComponent(conversation)}`,'GET',undefined,controller.signal,connection);
        if(controller.signal.aborted)return;
        result.slice().reverse().forEach(accept);
      } catch { if(!controller.signal.aborted)setError('Unable to refresh agent tasks.'); }
      if(!controller.signal.aborted)timer=setTimeout(()=>void discover(),5000);
    }
    void discover();
    return ()=>{controller.abort();clearTimeout(timer);streams.forEach(stream=>stream.close());};
  },[conversation,connection,refresh]);

  async function submit(path:string,body:unknown) {
    setBusy(true);setError('');
    try {
      const plan=await api<Plan>(path,'POST',body,undefined,connection);
      setPlans(items=>[plan,...items.filter(item=>item.id!==plan.id)]);
      if(path==='/agent/plans'){setTitle('');setLines('');}
      setRefresh(value=>value+1);
    }catch{setError('Task request rejected. Check permissions, limits and the latest revision.');}
    finally{setBusy(false);}
  }
  const tasks=lines.split('\n').map(line=>line.trim()).filter(Boolean);
  return <details className="agent-plans">
    <summary>Agent tasks ({plans.length}){running?' · running':''}</summary>
    {error && <p role="alert">{error}</p>}
    <button type="button" onClick={()=>setRefresh(value=>value+1)}>Refresh plans</button>
    {plans.map(plan=><details key={plan.id} open={plan.state==='running'}>
      <summary>{plan.title} · {plan.state} · r{plan.revision}</summary>
      <p>{plan.objective}</p>
      {plan.checkpoint && <p>Checkpoint · {plan.checkpoint.step_id} · {plan.checkpoint.restored?'restored':'saved'}
        {plan.checkpoint.compacted?' · context compacted':''} · Prompt {plan.checkpoint.prompt_tokens??'unknown'} / {plan.checkpoint.context_tokens??'unknown'}
        {' · '}Output {plan.checkpoint.output_tokens??'unknown'} · {plan.checkpoint.completion_reason??'no provider reason'}
      </p>}
      {plan.state==='pending'&&<button type="button" disabled={!enabled||busy||running} onClick={()=>void submit('/agent/plans/'+plan.id+'/run',{revision:plan.revision})}>Run plan</button>}
      {plan.state==='running'&&<button type="button" disabled={busy} onClick={()=>void submit('/agent/plans/'+plan.id+'/pause',{revision:plan.revision})}>Pause after step</button>}
      {['paused','blocked','failed'].includes(plan.state)&&<>
        <button type="button" disabled={busy||running||!enabled} onClick={()=>void submit('/agent/plans/'+plan.id+'/resume',{revision:plan.revision})}>Resume</button>
        {profile&&profile!==plan.profile_id&&<button type="button" disabled={busy||running||!enabled} onClick={()=>void submit('/agent/plans/'+plan.id+'/resume',{revision:plan.revision,profile_id:profile})}>Resume with {profile}</button>}
      </>}
      {['running','pending','paused','blocked'].includes(plan.state)&&<button type="button" disabled={busy} onClick={()=>void submit('/agent/plans/'+plan.id+'/cancel',{revision:plan.revision})}>Cancel plan</button>}
      {plan.state==='running'&&<button type="button" disabled={busy} onClick={()=>void submit('/agent/plans/'+plan.id+'/stop',{revision:plan.revision})}>Stop now</button>}
      {plan.steps.filter(s=>s.error==='permission_review_required'&&s.request_id).map(s=>
        <button key={s.request_id} type="button" disabled={!enabled||busy||running} onClick={()=>void submit('/agent/plans/'+plan.id+'/resume',{revision:plan.revision,review_request_id:s.request_id})}>Request fresh approval · {s.spec.title}</button>)}
      <Tree steps={plan.steps}/>
    </details>)}
    <details><summary>New plan</summary>
      <label>Plan title <input value={title} maxLength={200} onChange={e=>setTitle(e.target.value)}/></label>
      <label>Text tasks, one per line <textarea rows={2} value={lines} maxLength={8192} onChange={e=>setLines(e.target.value)}/></label>
      <label>Attempt limit <input type="number" min={1} max={3} value={attempts} onChange={e=>setAttempts(Number(e.target.value))}/></label>
      <label>Idle limit (seconds) <input type="number" min={5} max={1800} value={idle} onChange={e=>setIdle(Number(e.target.value))}/></label>
      <label>Time limit (seconds) <input type="number" min={10} max={1800} value={seconds} onChange={e=>setSeconds(Number(e.target.value))}/></label>
      <button type="button" disabled={!enabled||busy||running||!title.trim()||!tasks.length||tasks.length>32||!profile} onClick={()=>void submit('/agent/plans',{
        title:title.trim(),objective:title.trim(),conversation_id:conversation,profile_id:profile,
        limits:{max_steps:32,max_attempts:attempts,max_seconds:seconds,idle_seconds:idle},
        steps:tasks.map((instruction,index)=>({id:`task-${index+1}`,title:instruction.slice(0,120),instruction,dependencies:index?[`task-${index}`]:[]})),
      })}>Save plan</button>
    </details>
  </details>;
}
