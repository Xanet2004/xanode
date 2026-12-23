import { useCallback, useEffect, useRef, useState } from 'react';
import { api, type ServerConnection } from './chat';

interface VoiceProfile { id:string; label:string; language:string }
interface Capability { enabled:boolean; speech_configured:boolean; tts_configured:boolean; voices:VoiceProfile[] }
interface AudioPacket { turn:string; sequence:number; text:string; audio:string; sample_rate:number }
interface Call {
  socket:WebSocket; stream:MediaStream; audio:AudioContext; node:AudioWorkletNode; gain:GainNode;
  listening:boolean; readyForSpeech:boolean; muted:boolean; interrupting:boolean; turn:string; nextPlayback:number; sources:Set<AudioBufferSourceNode>;
}
function decodeAudio(context:AudioContext,data:string,rate:number):AudioBuffer {
  const bytes=Uint8Array.from(atob(data),char=>char.charCodeAt(0));
  if(rate!==24000||!bytes.length||bytes.length%2||bytes.length>1440000)throw new Error('Invalid voice audio.');
  const view=new DataView(bytes.buffer);
  const buffer=context.createBuffer(1,bytes.length/2,rate);
  const samples=buffer.getChannelData(0);
  for(let i=0;i<samples.length;i++)samples[i]=view.getInt16(i*2,true)/32768;
  return buffer;
}
function stopPlayback(call:Call) {
  for(const source of call.sources){source.onended=null;try{source.stop();}catch{/* Playback may already have ended. */}source.disconnect();}
  call.sources.clear();call.nextPlayback=call.audio.currentTime;call.turn='';
}

export default function VoicePanel({connection,conversation,profile,enabled,onActiveChange,onHistoryChanged}:{connection:ServerConnection;conversation:string;profile:string;enabled:boolean;onActiveChange:(active:boolean)=>void;onHistoryChanged:()=>void}) {
  const active=useRef<Call|undefined>(undefined);
  const preview=useRef<AudioContext|undefined>(undefined);
  const generation=useRef(0);
  const [capability,setCapability]=useState<Capability>();
  const [running,setRunning]=useState(false);
  const [retain,setRetain]=useState(false);
  const [automatic,setAutomatic]=useState(true);
  const [voice,setVoice]=useState('');
  const [speed,setSpeed]=useState(100);
  const [volume,setVolume]=useState(80);
  const [muted,setMuted]=useState(false);
  const [status,setStatus]=useState('');
  const [notice,setNotice]=useState('');
  const [transcript,setTranscript]=useState('');
  const [response,setResponse]=useState('');
  const release=useCallback(()=>{
    generation.current++;
    const call=active.current;active.current=undefined;
    if(call){call.listening=false;stopPlayback(call);call.node.disconnect();call.stream.getTracks().forEach(track=>track.stop());call.socket.close();void call.audio.close();}
    if(preview.current){void preview.current.close();preview.current=undefined;}
    onActiveChange(false);
  },[onActiveChange]);
  useEffect(()=>{
    const controller=new AbortController();
    void api<Capability>('/voice','GET',undefined,controller.signal,connection).then(value=>{setCapability(value);setVoice(previous=>value.voices.some(item=>item.id===previous)?previous:value.voices[0]?.id||'');}).catch(()=>{});
    return()=>{controller.abort();};
  },[connection]);
  useEffect(()=>()=>{release();},[release]); // The call is owned by this conversation-scoped component.

  function queueAudio(call:Call,packet:AudioPacket) {
    if(call.interrupting)return;
    if(call.turn && call.turn!==packet.turn)stopPlayback(call);
    call.turn=packet.turn;
    const source=call.audio.createBufferSource();source.buffer=decodeAudio(call.audio,packet.audio,packet.sample_rate);source.connect(call.gain);
    const start=Math.max(call.audio.currentTime+0.02,call.nextPlayback);
    call.nextPlayback=start+source.buffer.duration;call.sources.add(source);
    source.onended=()=>{call.sources.delete(source);source.disconnect();if(active.current===call&&!call.interrupting&&call.turn===packet.turn&&call.socket.readyState===WebSocket.OPEN)call.socket.send(JSON.stringify({type:'played',turn:packet.turn,sequence:packet.sequence}));};
    source.start(start);setResponse(previous=>previous+packet.text);
  }
  async function start() {
    const current=++generation.current;
    setRunning(true);onActiveChange(true);setStatus('Requesting microphone permission…');setNotice('');setTranscript('');setResponse('');setMuted(false);
    if(preview.current){void preview.current.close();preview.current=undefined;}
    let stream:MediaStream|undefined;
    let audio:AudioContext|undefined;
    let socket:WebSocket|undefined;
    try {
      const available=capability??await api<Capability>('/voice','GET',undefined,undefined,connection);
      if(!available.enabled||!available.speech_configured||!available.tts_configured){if(current===generation.current){setStatus('Local voice is not configured on this Core.');setRunning(false);onActiveChange(false);}return;}
      if(current!==generation.current)return;
      stream=await navigator.mediaDevices.getUserMedia({audio:{channelCount:1,echoCancellation:true,noiseSuppression:true},video:false});
      if(current!==generation.current){stream.getTracks().forEach(track=>track.stop());return;}
      audio=new AudioContext({sampleRate:16000});
      await audio.audioWorklet.addModule('/voice-capture.js');
      if(current!==generation.current){stream.getTracks().forEach(track=>track.stop());void audio.close();return;}
      socket=new WebSocket(connection.origin.replace(/^http:/,'ws:')+'/v1/voice/call');
      const node=new AudioWorkletNode(audio,'xanode-voice-capture');
      const gain=audio.createGain();gain.gain.value=volume/100;gain.connect(audio.destination);
      const call:Call={socket,stream,audio,node,gain,listening:false,readyForSpeech:false,muted:false,interrupting:false,turn:'',nextPlayback:0,sources:new Set()};
      active.current=call;
      const source=audio.createMediaStreamSource(stream);const silent=audio.createGain();silent.gain.value=0;source.connect(node);node.connect(silent);silent.connect(audio.destination);
      void audio.resume();
      node.port.onmessage=event=>{
        if(call.listening&&!call.muted&&socket?.readyState===WebSocket.OPEN){
          if(socket.bufferedAmount>38400){setStatus('Voice connection is too slow.');release();setRunning(false);return;}
          socket.send(event.data as ArrayBuffer);
        }
      };
      socket.onopen=()=>socket?.send(JSON.stringify({type:'start',workspace:connection.workspace||'personal',conversation,profile,microphone:true,retain_transcript:retain,voice:voice||available.voices[0]?.id||'',automatic,speed}));
      socket.onmessage=event=>{
        if(active.current!==call)return;
        try{
          const message=JSON.parse(String(event.data)) as {type:string;code?:string;samples?:number;text?:string;status?:string}&Partial<AudioPacket>;
          switch(message.type){
            case 'ready':call.readyForSpeech=true;call.listening=automatic;setStatus(automatic?'Listening':'Ready for push-to-talk');break;
            case 'status':call.readyForSpeech=message.status==='listening';call.listening=call.readyForSpeech&&automatic;if(call.readyForSpeech){call.interrupting=false;call.turn='';}else if(message.status==='thinking'){setResponse('');}setStatus(call.readyForSpeech&&!automatic?'Ready for push-to-talk':message.status||'');break;
            case 'transcript':setTranscript(message.text||'');break;
            case 'audio':queueAudio(call,message as AudioPacket);break;
            case 'interrupted':stopPlayback(call);call.interrupting=true;setStatus('Interrupted');if(retain)onHistoryChanged();break;
            case 'completed':if(retain)onHistoryChanged();break;
            case 'turn_error':stopPlayback(call);setNotice(`Voice error: ${message.code||'unavailable'}`);if(retain)onHistoryChanged();break;
            case 'error':setNotice(`Voice error: ${message.code||'unavailable'}`);break;
          }
        }catch{setStatus('Invalid voice response.');release();setRunning(false);}
      };
      socket.onerror=()=>setStatus('Voice is disabled or unavailable on this Core.');
      socket.onclose=()=>{if(active.current===call){release();setRunning(false);if(retain)onHistoryChanged();else{setTranscript('');setResponse('');}}};
    } catch(error) {
      stream?.getTracks().forEach(track=>track.stop());socket?.close();if(audio&&audio.state!=='closed')void audio.close();
      if(current===generation.current){release();setRunning(false);setStatus(error instanceof DOMException&&error.name==='NotAllowedError'?'Microphone permission denied.':'Microphone or voice transport unavailable.');}
    }
  }
  function command(type:string){const call=active.current;if(call?.socket.readyState===WebSocket.OPEN){if(type==='interrupt'){call.interrupting=true;stopPlayback(call);}if(type==='interrupt'||type==='end_turn'){call.listening=false;call.readyForSpeech=false;}call.socket.send(JSON.stringify({type}));}}
  async function previewVoice(){
    if(preview.current)void preview.current.close();
    const audio=new AudioContext();preview.current=audio;
    try{await audio.resume();const clip=await api<{audio:string;sample_rate:number}>('/voice/preview','POST',{voice,speed},undefined,connection);if(preview.current!==audio)return;const source=audio.createBufferSource();source.buffer=decodeAudio(audio,clip.audio,clip.sample_rate);const gain=audio.createGain();gain.gain.value=volume/100;source.connect(gain);gain.connect(audio.destination);source.onended=()=>{if(preview.current===audio){preview.current=undefined;void audio.close();}};source.start();}
    catch{if(preview.current===audio){preview.current=undefined;void audio.close();setStatus('Voice preview unavailable.');}}
  }
  return <section aria-label="Voice call">
    {!running?<><label>Voice <select value={voice} onChange={event=>setVoice(event.target.value)}>{capability?.voices.map(item=><option key={item.id} value={item.id}>{item.label}</option>)}</select></label>
      <label>Speed <input type="range" min={50} max={200} value={speed} onChange={event=>setSpeed(Number(event.target.value))}/>{speed}%</label>
      <label><input type="checkbox" checked={automatic} onChange={event=>setAutomatic(event.target.checked)}/>Automatic end of speech</label>
      <label><input type="checkbox" checked={retain} onChange={event=>setRetain(event.target.checked)}/>Save voice transcript</label>
      <button disabled={!enabled||!capability?.enabled||!capability?.tts_configured} onClick={()=>void previewVoice()}>Preview voice</button><button disabled={!enabled} onClick={()=>void start()}>Start call</button></>:<>{!automatic&&<button disabled={status!=='Ready for push-to-talk'} onClick={()=>{const call=active.current;if(call?.readyForSpeech){call.listening=true;setStatus('Listening');}}}>Start speech</button>}<button onClick={()=>command('end_turn')}>End speech</button><button onClick={()=>command('interrupt')}>Interrupt voice</button><button onClick={()=>{const call=active.current;if(call){call.muted=!call.muted;call.stream.getAudioTracks().forEach(track=>track.enabled=!call.muted);setMuted(call.muted);}}}>{muted?'Unmute microphone':'Mute microphone'}</button><button onClick={()=>{command('hangup');release();setRunning(false);setStatus('Call ended.');if(retain)onHistoryChanged();else{setTranscript('');setResponse('');}}}>Hang up</button></>}
    <label>Volume <input type="range" min={0} max={100} value={volume} onChange={event=>{const value=Number(event.target.value);setVolume(value);if(active.current)active.current.gain.gain.value=value/100;}}/>{volume}%</label>
    {status&&<small role="status">{status}</small>}{notice&&<p role="alert">{notice}</p>}{transcript&&<p>{transcript}</p>}{response&&<p>{response}</p>}
  </section>;
}
