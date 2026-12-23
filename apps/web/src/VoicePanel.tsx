import { useEffect, useRef, useState } from 'react';
import {api, type ServerConnection} from './chat';

interface Call { socket: WebSocket; stream: MediaStream; audio: AudioContext; node: AudioWorkletNode; ready: boolean }

export default function VoicePanel({connection,conversation,profile,enabled}:{connection:ServerConnection;conversation:string;profile:string;enabled:boolean}) {
  const active=useRef<Call|undefined>(undefined);
  const generation=useRef(0);
  const [running,setRunning]=useState(false);
  const [retain,setRetain]=useState(false);
  const [status,setStatus]=useState('');
  function release() {
    generation.current++;
    const call=active.current;
    active.current=undefined;
    if(call){call.ready=false;call.node.disconnect();call.stream.getTracks().forEach(track=>track.stop());call.socket.close();void call.audio.close();}
  }
  useEffect(()=>()=>{release();},[]);
  async function start() {
    const current=++generation.current;
    setRunning(true);setStatus('Requesting microphone permission…');
    let stream:MediaStream|undefined;
    let audio:AudioContext|undefined;
    let socket:WebSocket|undefined;
    try {
      const capability=await api<{enabled:boolean}>('/voice','GET',undefined,undefined,connection);
      if(!capability.enabled){if(current===generation.current){setStatus('Voice is disabled on this Core.');setRunning(false);}return;}
      if(current!==generation.current)return;
      stream=await navigator.mediaDevices.getUserMedia({audio:{channelCount:1,echoCancellation:true,noiseSuppression:true},video:false});
      if(current!==generation.current){stream.getTracks().forEach(track=>track.stop());return;}
      audio=new AudioContext({sampleRate:16000});
      await audio.audioWorklet.addModule('/voice-capture.js');
      if(current!==generation.current){stream.getTracks().forEach(track=>track.stop());void audio.close();return;}
      socket=new WebSocket(connection.origin.replace(/^http:/,'ws:')+'/v1/voice/call');
      const node=new AudioWorkletNode(audio,'xanode-voice-capture');
      const call:Call={socket,stream,audio,node,ready:false};
      active.current=call;
      const source=audio.createMediaStreamSource(stream);const silent=audio.createGain();silent.gain.value=0;source.connect(node);node.connect(silent);silent.connect(audio.destination);
      void audio.resume();
      node.port.onmessage=event=>{
        if(call.ready && socket?.readyState===WebSocket.OPEN) {
          if(socket.bufferedAmount>38400){setStatus('Voice connection is too slow.');release();setRunning(false);return;}
          socket.send(event.data as ArrayBuffer);
        }
      };
      socket.onopen=()=>socket?.send(JSON.stringify({type:'start',workspace:connection.workspace||'personal',conversation,profile,microphone:true,retain_transcript:retain,voice:''}));
      socket.onmessage=event=>{
        const message=JSON.parse(String(event.data)) as {type:string;code?:string;samples?:number;text?:string};
        if(message.type==='ready'){call.ready=true;setStatus('Listening');}
        else if(message.type==='captured')setStatus(`Captured ${message.samples||0} samples`);
        else if(message.type==='transcript')setStatus(message.text||'No speech detected.');
        else if(message.type==='interrupted')setStatus('Interrupted');
        else if(message.type==='error')setStatus(`Voice error: ${message.code||'unavailable'}`);
      };
      socket.onerror=()=>setStatus('Voice is disabled or unavailable on this Core.');
      socket.onclose=()=>{if(active.current===call){release();setRunning(false);}};
    } catch(error) {
      stream?.getTracks().forEach(track=>track.stop());socket?.close();if(audio)void audio.close();
      if(current===generation.current){release();setRunning(false);setStatus(error instanceof DOMException&&error.name==='NotAllowedError'?'Microphone permission denied.':'Microphone or voice transport unavailable.');}
    }
  }
  function command(type:string){const socket=active.current?.socket;if(socket?.readyState===WebSocket.OPEN)socket.send(JSON.stringify({type}));}
  return <section aria-label="Voice call">
    {!running?<><label><input type="checkbox" checked={retain} onChange={event=>setRetain(event.target.checked)}/>Save voice transcript</label><button disabled={!enabled} onClick={()=>void start()}>Start call</button></>:<><button onClick={()=>command('end_turn')}>End speech</button><button onClick={()=>command('interrupt')}>Interrupt voice</button><button onClick={()=>{command('hangup');release();setRunning(false);setStatus('Call ended.');}}>Hang up</button></>}
    {status&&<small role="status">{status}</small>}
  </section>;
}
