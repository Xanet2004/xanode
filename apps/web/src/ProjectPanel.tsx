import { useState } from 'react';
import { api, type ServerConnection } from './chat';

interface Root { id: string; device: string; writable: boolean; git?: {branch: string; commit: string} | null; instructions?: string | null }
interface Task { id: string; title: string; plan: string; revision: number }
interface Run { id: string; task_id: string; task_revision: number; command: string; status: string; exit_code: number | null; stdout: string; stderr: string; truncated: boolean }
interface Project { preferences: {icon: string; color: string}; roots: Root[]; tasks: Task[]; decisions: {id: string; text: string}[]; commands: {id: string; root: string}[]; runs: Run[] }
interface Preview { request: {task_id:string;revision:number;command:string}; root:string; image:string; argv:string[]; snapshot_digest:string }

export default function ProjectPanel({connection,online,preferencesChanged}:{connection:ServerConnection;online:boolean;preferencesChanged:()=>Promise<void>}) {
  const [project,setProject]=useState<Project>();
  const [icon,setIcon]=useState('');
  const [color,setColor]=useState('');
  const [taskId,setTaskId]=useState('');
  const [title,setTitle]=useState('');
  const [plan,setPlan]=useState('');
  const [decision,setDecision]=useState('');
  const [rootId,setRootId]=useState('');
  const [path,setPath]=useState('');
  const [diff,setDiff]=useState<unknown>();
  const [command,setCommand]=useState('');
  const [preview,setPreview]=useState<Preview>();
  const [busy,setBusy]=useState(false);
  const [notice,setNotice]=useState('');
  const request=<T,>(path:string,method='GET',body?:unknown)=>api<T>(path,method,body,AbortSignal.timeout(60000),connection);
  const selected=project?.tasks.find(task=>task.id===taskId);
  const root=rootId||project?.roots[0]?.id||'';
  const testCommand=command||project?.commands[0]?.id||'';
  async function load(){const value=await request<Project>('/project');setProject(value);setIcon(value.preferences.icon);setColor(value.preferences.color);setPreview(undefined);}
  async function action(job:()=>Promise<void>){setBusy(true);setNotice('');try{await job();}catch(e){setNotice(e instanceof Error?e.message:'Project request failed.');}finally{setBusy(false);}}
  function chooseTask(id:string){const task=project?.tasks.find(item=>item.id===id);setTaskId(id);setTitle(task?.title||'');setPlan(task?.plan||'');setPreview(undefined);}
  const enabled=online&&!busy;
  return <section aria-label="Project coding">
    <button disabled={!enabled} onClick={()=>void action(load)}>Load project details</button>
    {project&&<>
      <label>Project icon <input value={icon} maxLength={16} onChange={event=>setIcon(event.target.value)}/></label>
      <label>Project color <input value={color} maxLength={7} placeholder="#RRGGBB" onChange={event=>setColor(event.target.value)}/></label>
      <button disabled={!enabled} onClick={()=>void action(async()=>{await request('/project','POST',{icon,color});await load();await preferencesChanged();})}>Save project appearance</button>
      {project.roots.length===0&&<p>No authorized project roots configured.</p>}
      {project.roots.map(item=><details key={item.id}><summary>{item.id} · {item.device} · {item.writable?'Writable':'Read only'}</summary><p>{item.git?`${item.git.branch} · ${item.git.commit}`:'Git metadata unavailable'}</p>{item.instructions&&<pre>{item.instructions}</pre>}<button disabled={!enabled} onClick={()=>void action(async()=>{await request('/project/open-root','POST',{root:item.id});setNotice('File manager requested on the Core device.');})}>Open project directory</button></details>)}
      <label>Project task <select value={taskId} disabled={!enabled} onChange={event=>chooseTask(event.target.value)}><option value="">New task</option>{project.tasks.map(task=><option key={task.id} value={task.id}>{task.title} (r{task.revision})</option>)}</select></label>
      <label>Task title <input value={title} maxLength={200} onChange={event=>setTitle(event.target.value)}/></label>
      <label>Task plan <textarea value={plan} maxLength={8192} onChange={event=>setPlan(event.target.value)}/></label>
      <button disabled={!enabled||!title.trim()} onClick={()=>void action(async()=>{if(selected){await request(`/project/tasks/${selected.id}`,'POST',{title,plan,revision:selected.revision});}else{const task=await request<Task>('/project/tasks','POST',{title,plan});setTaskId(task.id);}await load();})}>{selected?'Save task plan':'Create task'}</button>
      {project.roots.length>0&&<details><summary>Git changes</summary><label>Project root <select value={root} onChange={event=>{setRootId(event.target.value);setDiff(undefined);}}>{project.roots.map(item=><option key={item.id} value={item.id}>{item.id}</option>)}</select></label><label>Diff path (optional) <input value={path} onChange={event=>setPath(event.target.value)}/></label><button disabled={!enabled||!root} onClick={()=>void action(async()=>setDiff(await request('/project/source','POST',{root,query:{action:'diff',path:path.trim()||null}})))}>Inspect Git changes</button>{diff!==undefined&&<pre>{typeof diff==='object'&&diff!==null&&'diff' in diff?String(diff.diff):JSON.stringify(diff,null,2)}</pre>}</details>}
      {project.commands.length>0&&<details><summary>Isolated tests</summary><label>Test command <select value={testCommand} onChange={event=>{setCommand(event.target.value);setPreview(undefined);}}>{project.commands.map(item=><option key={item.id} value={item.id}>{item.id} · {item.root}</option>)}</select></label><button disabled={!enabled||!selected||!testCommand} onClick={()=>void action(async()=>{if(selected)setPreview(await request<Preview>('/project/tests/preview','POST',{task_id:selected.id,revision:selected.revision,command:testCommand}));})}>Review test snapshot</button>{preview&&<><pre>{JSON.stringify(preview,null,2)}</pre><button disabled={!enabled} onClick={()=>void action(async()=>{const result=await request<Run>('/project/tests/run','POST',preview);await load();setNotice(`Test ${result.status}${result.exit_code===null?'':` · exit ${result.exit_code}`}`);})}>Run confirmed test</button></>}</details>}
      {project.runs.map(run=><details key={run.id}><summary>{run.command} · {run.status} · {run.exit_code===null?'No exit code':`exit ${run.exit_code}`} · task r{run.task_revision}</summary><pre>{run.stdout}{run.stderr&&`\n${run.stderr}`}</pre>{run.truncated&&<small>Output truncated</small>}</details>)}
      <label>Project decision <textarea value={decision} maxLength={4096} onChange={event=>setDecision(event.target.value)}/></label>
      <button disabled={!enabled||!decision.trim()} onClick={()=>void action(async()=>{await request('/project/decisions','POST',{text:decision});setDecision('');await load();})}>Record decision</button>
      {project.decisions.map(item=><div key={item.id}><p>{item.text}</p><button disabled={!enabled} onClick={()=>void action(async()=>{await request('/memory','POST',{text:`Project decision: ${item.text}`});setNotice('Decision saved to project memory.');})}>Remember decision</button></div>)}
    </>}
    {notice&&<p>{notice}</p>}
  </section>;
}
