import { spawn, type ChildProcess } from 'node:child_process';
import { once } from 'node:events';
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createServer } from 'node:http';
import type { AddressInfo } from 'node:net';
import { expect, test } from '@playwright/test';
import fixture from '../../../tests/fixtures/health.json' with { type: 'json' };

const binary = process.env.XANODE_SERVER_BIN;
const port = Number(process.env.XANODE_E2E_CORE_PORT || 3210);
const origin = `http://127.0.0.1:${port}`;
const healthEndpoint = origin + '/v1/health';

async function stopServer(server: ChildProcess) {
  if (!server.pid || server.exitCode !== null || server.signalCode !== null) return;
  const exited = once(server, 'exit');
  server.kill();
  await exited;
}

test('real Core lifecycle and persistent mock chat are reflected by the browser', async ({ page }) => {
  test.setTimeout(60_000);
  test.skip(!binary, 'Set XANODE_SERVER_BIN to the built server executable for the live smoke test.');
  if (!binary) return;
  const data = await mkdtemp(join(tmpdir(), 'xanode-e2e-'));
  const config = join(data, 'core.toml');
  await writeFile(config, `bind = "127.0.0.1:${port}"\n`);
  await page.addInitScript(value => localStorage.setItem('xanode.server', value), origin);
  await page.goto('/');
  await expect(page.locator('.connection').getByRole('status')).toContainText('Offline', { timeout: 8000 });
  const start = () => spawn(binary, [], {
    env: { ...process.env, XANODE_CONFIG: config, XANODE_DATA_DIR: data },
    stdio: 'ignore',
    windowsHide: true,
  });
  let server = start();
  async function ready() {
    await expect.poll(async () => {
      try {
        const response = await fetch(healthEndpoint, { signal: AbortSignal.timeout(1000) });
        return await response.json();
      } catch {
        return null;
      }
    }, { timeout: 10000 }).toEqual(fixture);
  }
  try {
    await once(server, 'spawn');
    await ready();
    await page.getByRole('button', { name: 'Refresh status' }).click();
    await expect(page.locator('.connection').getByRole('status')).toContainText('Online');
    await expect(page.getByText(fixture.version, { exact: true }).last()).toBeVisible();
    await page.getByRole('textbox', { name: 'Conversation title' }).fill('First synthetic conversation');
    await page.getByRole('button', { name: 'New conversation', exact: true }).click();
    const voicePanel=page.getByRole('region',{name:'Voice call'});
    await expect(voicePanel.getByRole('checkbox',{name:'Save voice transcript'})).not.toBeChecked();
    await voicePanel.getByRole('button',{name:'Start call'}).click();
    await expect(voicePanel.getByText('Local voice is not configured on this Core.')).toBeVisible();
    await page.getByRole('textbox', { name: 'Message', exact: true }).fill('First synthetic message');
    await page.getByRole('button', { name: 'Send', exact: true }).click();
    await expect(page.getByText('This is a deterministic local mock response.', { exact: true })).toBeVisible();
    await page.getByText('Memories', { exact: true }).click();
    await page.getByRole('textbox', { name: 'New memory' }).fill('Synthetic memory: bicycle is green');
    await page.getByRole('button', { name: 'Save memory' }).click();
    await expect(page.getByText('Synthetic memory: bicycle is green', { exact: true })).toBeVisible();
    await page.getByText('Model settings', { exact: true }).click();
    await page.getByRole('button', { name: 'Load model settings' }).click();
    await page.getByRole('spinbutton', { name: 'Output tokens' }).fill('128');
    await page.getByRole('button', { name: 'Save profile' }).click();
    await expect(page.getByText('Profile saved.')).toBeVisible();
    await page.getByRole('button', { name: 'Pin', exact: true }).click();
    await expect(page.getByText('active · revision 2 · pinned')).toBeVisible();
    await page.route('**/v1/voice', route=>route.fulfill({json:{enabled:true,speech_configured:true,tts_configured:true,voices:[{id:'english-female',label:'English fixture',language:'en-us'}]},headers:{'Access-Control-Allow-Origin':'*'}}));
    await page.evaluate(()=>Object.defineProperty(navigator.mediaDevices,'getUserMedia',{configurable:true,value:()=>Promise.reject(new DOMException('Synthetic permission denial','NotAllowedError'))}));
    await page.getByRole('textbox', { name: 'Conversation title' }).fill('Second synthetic conversation');
    await page.getByRole('button', { name: 'New conversation', exact: true }).click();
    await expect(voicePanel.getByRole('option',{name:'English fixture'})).toHaveCount(1);
    await voicePanel.getByRole('button',{name:'Start call'}).click();
    await expect(voicePanel.getByText('Microphone permission denied.')).toBeVisible();
    await page.unroute('**/v1/voice');
    await page.evaluate(()=>Reflect.deleteProperty(navigator.mediaDevices,'getUserMedia'));
    await page.getByRole('textbox', { name: 'Message', exact: true }).fill('Second synthetic message');
    await page.getByRole('button', { name: 'Send', exact: true }).click();
    await expect(page.getByText('This is a deterministic local mock response.', { exact: true })).toBeVisible();
    await stopServer(server);
    await expect(page.locator('.connection').getByRole('status')).toContainText('Offline', { timeout: 9000 });
    server = start();
    await once(server, 'spawn');
    await ready();
    await page.getByRole('button', { name: 'Refresh status' }).click();
    await expect(page.locator('.connection').getByRole('status')).toContainText('Online');
    await page.getByRole('button', { name: 'First synthetic conversation', exact: true }).click();
    await expect(page.getByText('First synthetic message', { exact: true })).toBeVisible();
    await expect(page.getByText('This is a deterministic local mock response.', { exact: true })).toBeVisible();
    await page.getByText('Core activity', {exact:true}).click();
    await expect(page.getByText('turn · committed',{exact:true})).toBeVisible();
    await page.getByRole('button', { name: 'Second synthetic conversation', exact: true }).click();
    await expect(page.getByText('Second synthetic message', { exact: true })).toBeVisible();
    await page.getByRole('button', { name: 'Load memories' }).click();
    await expect(page.getByText('Synthetic memory: bicycle is green', { exact: true })).toBeVisible();
    await page.getByRole('textbox', { name: 'Search memories' }).fill('bicycle');
    await page.getByRole('button', { name: 'Search memories', exact: true }).click();
    await expect(page.getByText('Synthetic memory: bicycle is green', { exact: true })).toBeVisible();
    const workspace = page.getByRole('region', {name:'Workspaces'});
    await workspace.getByRole('button',{name:'Load workspaces'}).click();
    await workspace.getByRole('textbox',{name:'Title',exact:true}).fill('Synthetic web project');
    await workspace.getByRole('button',{name:'Create workspace'}).click();
    await workspace.getByRole('combobox',{name:'Active workspace'}).selectOption({label:'Synthetic web project (project)'});
    await expect(workspace.getByText('Workspace: Synthetic web project')).toBeVisible();
    const project=workspace.getByRole('region',{name:'Project coding'});
    await project.getByRole('button',{name:'Load project details'}).click();
    await project.getByRole('textbox',{name:'Project icon'}).fill('R');
    await project.getByRole('textbox',{name:'Project color'}).fill('#55aa88');
    await project.getByRole('button',{name:'Save project appearance'}).click();
    await expect(page.getByRole('navigation',{name:'Project navigation'}).getByRole('button',{name:'R Synthetic web project'})).toBeVisible();
    await project.getByRole('textbox',{name:'Task title'}).fill('Synthetic fixture task');
    await project.getByRole('textbox',{name:'Task plan'}).fill('Inspect and test the fixture');
    await project.getByRole('button',{name:'Create task'}).click();
    await expect(project.getByRole('option',{name:'Synthetic fixture task (r1)'})).toHaveCount(1);
    await project.getByRole('textbox',{name:'Project decision'}).fill('Keep the fixture interface');
    await project.getByRole('button',{name:'Record decision'}).click();
    await expect(project.getByText('Keep the fixture interface',{exact:true})).toBeVisible();
    await project.getByRole('button',{name:'Remember decision'}).click();
    await expect(project.getByText('Decision saved to project memory.')).toBeVisible();
    await expect(page.getByRole('button',{name:'First synthetic conversation',exact:true})).toHaveCount(0);
    await page.getByText('Memories',{exact:true}).click();
    await page.getByRole('textbox',{name:'New memory'}).fill('Synthetic project plum');
    await page.getByRole('button',{name:'Save memory'}).click();
    await expect(page.getByText('Synthetic project plum',{exact:true})).toBeVisible();
    await page.getByRole('navigation',{name:'Project navigation'}).getByRole('button',{name:'Personal',exact:true}).click();
    await expect(page.getByRole('button',{name:'First synthetic conversation',exact:true})).toBeVisible();
    await page.getByText('Memories',{exact:true}).click();
    await page.getByRole('textbox',{name:'Search memories'}).fill('plum');
    await page.getByRole('button',{name:'Search memories',exact:true}).click();
    await expect(page.getByText('Synthetic project plum',{exact:true})).toHaveCount(0);
    await workspace.getByRole('checkbox',{name:'Synthetic web project'}).click();
    await expect(workspace.getByRole('checkbox',{name:'Synthetic web project'})).toBeChecked();
    await page.getByRole('button',{name:'Search memories',exact:true}).click();
    await expect(page.getByText('Synthetic project plum',{exact:true})).toBeVisible();
    await expect(page.getByText('Shared memory · read-only',{exact:true})).toBeVisible();
    await workspace.getByRole('checkbox',{name:'Synthetic web project'}).click();
    await expect(workspace.getByRole('checkbox',{name:'Synthetic web project'})).not.toBeChecked();
    await page.getByRole('button',{name:'Search memories',exact:true}).click();
    await expect(page.getByText('Synthetic project plum',{exact:true})).toHaveCount(0);
    await page.getByRole('button',{name:'First synthetic conversation',exact:true}).click();
    const png=await page.evaluate(()=>{const canvas=document.createElement('canvas');canvas.width=32;canvas.height=16;const context=canvas.getContext('2d')!;context.fillStyle='#ff0000';context.fillRect(0,0,32,16);return canvas.toDataURL('image/png').split(',')[1];});
    const input=page.getByLabel('Attach files or images');
    const file={name:'synthetic.png',mimeType:'image/png',buffer:Buffer.from(png,'base64')};
    await expect(input).toBeEnabled();
    await input.setInputFiles(file);
    await expect(page.getByAltText('Draft image')).toBeVisible();
    await page.getByRole('button',{name:'Remove image',exact:true}).click();
    await expect(page.getByAltText('Draft image')).toHaveCount(0);
    const sourceFile={name:'fixture.rs',mimeType:'text/plain',buffer:Buffer.from('fn fixture() {}\n')};
    await expect(input).toBeEnabled();
    await input.setInputFiles(sourceFile);
    await expect(page.getByRole('button',{name:'Remove file',exact:true})).toBeVisible();
    await page.getByRole('button',{name:'Remove file',exact:true}).click();
    await expect(page.getByRole('button',{name:'Remove file',exact:true})).toHaveCount(0);
    await expect(input).toBeEnabled();
    await input.setInputFiles(sourceFile);
    await expect(page.getByRole('button',{name:'Remove file',exact:true})).toBeVisible();
    await page.getByRole('textbox',{name:'Message',exact:true}).fill('Review synthetic source');
    await page.getByRole('button',{name:'Send',exact:true}).click();
    await expect(page.getByRole('button',{name:'View file',exact:true})).toBeVisible();
    await page.getByRole('button',{name:'View file',exact:true}).click();
    await expect(page.getByText('fn fixture() {}',{exact:true})).toBeVisible();
    await expect(page.getByRole('button',{name:'Stop',exact:true})).toHaveCount(0);
    await page.getByRole('button',{name:'Attach file again',exact:true}).click();
    await expect(page.getByRole('button',{name:'Remove file',exact:true})).toBeVisible();
    await page.getByRole('button',{name:'Remove file',exact:true}).click();
    await expect(page.getByRole('button',{name:'Remove file',exact:true})).toHaveCount(0);
    await expect(input).toBeEnabled();
    await input.setInputFiles(file);
    await expect(page.getByAltText('Draft image')).toBeVisible();
    await page.getByRole('textbox',{name:'Message',exact:true}).fill('What is in this synthetic image?');
    await page.getByRole('button',{name:'Send',exact:true}).click();
    await expect(page.getByRole('alert')).toContainText('cannot process images');
    await page.getByRole('button',{name:'View image',exact:true}).click();
    await expect(page.getByAltText('Conversation attachment')).toBeVisible();
    await page.getByRole('button',{name:'Reanalyze image',exact:true}).click();
    await expect(page.getByAltText('Draft image')).toBeVisible();
    await page.getByRole('button',{name:'Remove image',exact:true}).click();
    await expect(page.getByAltText('Draft image')).toHaveCount(0);
    const composer=page.getByRole('textbox',{name:'Message',exact:true});
    const shortcut=page.getByLabel('Send shortcut');
    for (const [mode,sendKey,newline] of [['enter','Enter','Shift+Enter'],['shift-enter','Shift+Enter','Enter'],['ctrl-enter','Control+Enter','Enter']]) {
      const responses=page.getByText('This is a deterministic local mock response.',{exact:true});
      const before=await responses.count();
      await shortcut.selectOption(mode);
      await composer.fill(`Synthetic shortcut ${mode}`);
      await composer.press(newline);
      await expect(composer).toHaveValue(`Synthetic shortcut ${mode}\n`);
      await composer.press(sendKey);
      await expect(page.getByText(`Synthetic shortcut ${mode}`,{exact:true})).toBeVisible();
      await expect(responses).toHaveCount(before+1);
      await expect(page.getByRole('button',{name:'Stop',exact:true})).toHaveCount(0,{timeout:10000});
      await expect(composer).toHaveValue('');
    }
    const tasks=page.locator('.agent-plans');
    await tasks.locator('summary').first().click();
    await tasks.getByText('New plan',{exact:true}).click();
    await tasks.getByLabel('Plan title').fill('Synthetic web plan');
    await tasks.getByLabel('Text tasks, one per line').fill('Draft synthetic text\nCheck the synthetic draft');
    await tasks.getByRole('button',{name:'Save plan'}).click();
    await tasks.getByText(/Synthetic web plan · pending/).click();
    await tasks.getByRole('button',{name:'Run plan'}).click();
    await expect(tasks.getByText(/Synthetic web plan · completed/)).toBeVisible({timeout:15000});
    await tasks.getByText(/Synthetic web plan · completed/).click();
    await expect(tasks.getByText('Check the synthetic draft · completed')).toBeVisible();
    await page.reload();
    await page.getByRole('button',{name:'First synthetic conversation',exact:true}).click();
    await tasks.locator('summary').first().click();
    await expect(tasks.getByText(/Synthetic web plan · completed/)).toBeVisible();
  } finally {
    await stopServer(server);
    await rm(data, { recursive: true, force: true });
  }
});

test('real Core presents a one-use tool approval and renders the actual provider answer', async ({page})=>{
  test.setTimeout(60_000);
  test.skip(!binary,'Set XANODE_SERVER_BIN to the built server executable.');
  if(!binary)return;
  const provider=createServer(async(req,res)=>{
    res.setHeader('content-type','application/json');
    if(req.url==='/api/tags'){res.end(JSON.stringify({models:[{name:'tool-fixture'}]}));return;}
    if(req.url==='/api/show'){res.end(JSON.stringify({capabilities:['completion','tools']}));return;}
    if(req.url==='/api/chat'){
      const chunks:Buffer[]=[];for await(const chunk of req)chunks.push(Buffer.from(chunk));
      const body=JSON.parse(Buffer.concat(chunks).toString()) as {messages:{role:string;content:string}[]};
      const last=body.messages.at(-1);
      res.setHeader('content-type','application/x-ndjson');
      if(last?.role==='tool'){
        const result=JSON.parse(last.content) as {text?:string};
        res.write(JSON.stringify({message:{content:result.text==='Synthetic approved fact'?'# Tool completed\n\n```text\napproved\n```':'Tool failed'},done:false})+'\n');
      }else res.write(JSON.stringify({message:{tool_calls:[{function:{name:'memory_create',arguments:{text:'Synthetic approved fact'}}}]},done:false})+'\n');
      res.end(JSON.stringify({done:true,eval_count:10,prompt_eval_count:100})+'\n');return;
    }
    res.statusCode=404;res.end('{}');
  });
  provider.listen(0,'127.0.0.1');await once(provider,'listening');
  const endpoint=`http://127.0.0.1:${(provider.address() as AddressInfo).port}`;
  const data=await mkdtemp(join(tmpdir(),'xanode-e2e-tools-'));const config=join(data,'core.toml');
  await writeFile(config,`bind = "127.0.0.1:${port}"\n[[profiles]]\nid="tool-fixture"\nlabel="Tool fixture"\nkind="ollama"\nmodel="tool-fixture"\nendpoint="${endpoint}"\ncontext_tokens=16384\nmax_output_tokens=4096\n`);
  const server=spawn(binary,[],{env:{...process.env,XANODE_CONFIG:config,XANODE_DATA_DIR:data},stdio:'ignore',windowsHide:true});
  try{
    await page.addInitScript(value=>localStorage.setItem('xanode.server',value),origin);
    await page.goto('/');
    await expect.poll(async()=>{try{return (await fetch(healthEndpoint)).ok;}catch{return false;}},{timeout:10000}).toBe(true);
    await page.getByRole('button',{name:'Refresh status'}).click();await expect(page.locator('.connection').getByRole('status')).toContainText('Online');
    await page.getByRole('textbox',{name:'Conversation title'}).fill('Tool approval fixture');
    await page.getByRole('button',{name:'New conversation',exact:true}).click();
    await page.getByRole('textbox',{name:'Message',exact:true}).fill('Store a synthetic fact');
    await page.getByRole('button',{name:'Send',exact:true}).click();
    await page.getByRole('button',{name:'Review permission'}).click();
    await expect(page.getByText('memory_create',{exact:true})).toBeVisible();
    await expect(page.getByText('Synthetic approved fact',{exact:false})).toBeVisible();
    await page.getByRole('button',{name:'Approve once'}).click();
    await expect(page.getByRole('heading',{name:'Tool completed'})).toBeVisible();
    await expect(page.getByRole('button',{name:'Copy code'})).toBeVisible();
    await expect(page.getByRole('button',{name:'Copy code'})).toBeEnabled();
    await expect(page.getByRole('button',{name:'Approve once'})).toHaveCount(0);
  }finally{await stopServer(server);provider.closeAllConnections();await new Promise<void>(resolve=>provider.close(()=>resolve()));await rm(data,{recursive:true,force:true});}
});
