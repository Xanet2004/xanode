//! Native local voice I/O. Capture and playback streams live only on explicit call threads.
use base64::{Engine as _, engine::general_purpose::STANDARD};
use cpal::{
    FromSample, Sample, SampleFormat, SizedSample,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use eframe::egui;
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    io::ErrorKind,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU8, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};
use tungstenite::{Message, stream::MaybeTlsStream};
const RATE: u32 = 16_000;
const FRAME_SAMPLES: usize = 1600;

struct Resampler {
    rate: u32,
    phase: u32,
    sum: f32,
    count: u32,
    frame: Vec<u8>,
}
impl Resampler {
    fn new(rate: u32) -> Self {
        Self {
            rate,
            phase: 0,
            sum: 0.,
            count: 0,
            frame: Vec::with_capacity(FRAME_SAMPLES * 2),
        }
    }
    fn clear(&mut self) {
        self.phase = 0;
        self.sum = 0.;
        self.count = 0;
        self.frame.clear();
    }
    fn push(&mut self, value: f32, mut emit: impl FnMut(Vec<u8>)) {
        self.sum += value;
        self.count += 1;
        self.phase += RATE;
        if self.phase >= self.rate {
            let sample = (self.sum / self.count as f32 * 32767.).clamp(-32768., 32767.) as i16;
            while self.phase >= self.rate {
                self.phase -= self.rate;
                self.frame.extend_from_slice(&sample.to_le_bytes());
                if self.frame.len() == FRAME_SAMPLES * 2 {
                    emit(std::mem::replace(
                        &mut self.frame,
                        Vec::with_capacity(FRAME_SAMPLES * 2),
                    ));
                }
            }
            self.sum = 0.;
            self.count = 0;
        }
    }
}
struct CaptureFlags {
    stop: Arc<AtomicBool>,
    listening: Arc<AtomicBool>,
    muted: Arc<AtomicBool>,
}
fn capture<T: SizedSample + Sample>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    sender: mpsc::SyncSender<Vec<u8>>,
    flags: CaptureFlags,
) -> Result<cpal::Stream, String>
where
    f32: FromSample<T>,
{
    let mut resampler = Resampler::new(config.sample_rate);
    let channels = config.channels as usize;
    let on_error = flags.stop.clone();
    device
        .build_input_stream(
            config,
            move |data: &[T], _| {
                if flags.stop.load(Ordering::Relaxed)
                    || !flags.listening.load(Ordering::Relaxed)
                    || flags.muted.load(Ordering::Relaxed)
                {
                    resampler.clear();
                    return;
                }
                for row in data.chunks_exact(channels) {
                    let sample = row
                        .iter()
                        .map(|value| f32::from_sample(*value))
                        .sum::<f32>()
                        / channels as f32;
                    resampler.push(sample, |bytes| {
                        if sender.try_send(bytes).is_err() {
                            flags.stop.store(true, Ordering::Relaxed);
                        }
                    });
                }
            },
            move |_| {
                on_error.store(true, Ordering::Relaxed);
            },
            None,
        )
        .map_err(|_| "Microphone permission or device unavailable.".into())
}
fn microphone(
    sender: mpsc::SyncSender<Vec<u8>>,
    flags: CaptureFlags,
) -> Result<cpal::Stream, String> {
    let device = cpal::default_host()
        .default_input_device()
        .ok_or("No microphone available.")?;
    let config = device
        .default_input_config()
        .map_err(|_| "Microphone configuration unavailable.")?;
    let format = config.sample_format();
    let config = config.config();
    let stream = match format {
        SampleFormat::F32 => capture::<f32>(&device, config, sender, flags),
        SampleFormat::I16 => capture::<i16>(&device, config, sender, flags),
        SampleFormat::U16 => capture::<u16>(&device, config, sender, flags),
        _ => Err("Unsupported microphone format.".into()),
    }?;
    stream
        .play()
        .map_err(|_| "Microphone could not be started.")?;
    Ok(stream)
}

struct PlaybackChunk {
    turn: String,
    sequence: u32,
    samples: Vec<f32>,
    position: usize,
}
type Queue = Arc<Mutex<VecDeque<PlaybackChunk>>>;
fn output<T: SizedSample + Sample + FromSample<f32>>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    queue: Queue,
    ack: mpsc::SyncSender<(String, u32)>,
    volume: Arc<AtomicU8>,
    stop: Arc<AtomicBool>,
) -> Result<cpal::Stream, String> {
    let channels = config.channels as usize;
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _| {
                let mut queued = queue.try_lock().ok();
                let gain = f32::from(volume.load(Ordering::Relaxed)) / 100.;
                for frame in data.chunks_mut(channels) {
                    let mut sample = 0.;
                    if let Some(queue) = queued.as_mut()
                        && let Some(chunk) = queue.front_mut()
                    {
                        sample = chunk.samples[chunk.position] * gain;
                        chunk.position += 1;
                        if chunk.position == chunk.samples.len() {
                            let chunk = queue.pop_front().unwrap();
                            let _ = ack.try_send((chunk.turn, chunk.sequence));
                        }
                    }
                    frame.fill(T::from_sample(sample));
                }
            },
            move |_| {
                stop.store(true, Ordering::Relaxed);
            },
            None,
        )
        .map_err(|_| "Audio playback unavailable.".into())
}
struct Playback {
    _stream: cpal::Stream,
    queue: Queue,
    rate: u32,
    acks: mpsc::Receiver<(String, u32)>,
}
impl Playback {
    fn new(volume: Arc<AtomicU8>, stop: Arc<AtomicBool>) -> Result<Self, String> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or("No audio output device available.")?;
        let config = device
            .default_output_config()
            .map_err(|_| "Audio output configuration unavailable.")?;
        let rate = config.sample_rate();
        let format = config.sample_format();
        let config = config.config();
        let queue = Arc::new(Mutex::new(VecDeque::new()));
        let (sender, acks) = mpsc::sync_channel(4);
        let stream = match format {
            SampleFormat::F32 => {
                output::<f32>(&device, config, queue.clone(), sender, volume, stop)
            }
            SampleFormat::I16 => {
                output::<i16>(&device, config, queue.clone(), sender, volume, stop)
            }
            SampleFormat::U16 => {
                output::<u16>(&device, config, queue.clone(), sender, volume, stop)
            }
            _ => Err("Unsupported audio output format.".into()),
        }?;
        stream
            .play()
            .map_err(|_| "Audio output could not be started.")?;
        Ok(Self {
            _stream: stream,
            queue,
            rate,
            acks,
        })
    }
    fn enqueue(&self, turn: String, sequence: u32, audio: &str, rate: u64) -> Result<(), String> {
        let raw = STANDARD.decode(audio).map_err(|_| "Invalid voice audio.")?;
        if rate != 24_000 || raw.is_empty() || !raw.len().is_multiple_of(2) || raw.len() > 1_440_000
        {
            return Err("Invalid voice audio.".into());
        }
        let original: Vec<f32> = raw
            .as_chunks::<2>()
            .0
            .iter()
            .map(|bytes| f32::from(i16::from_le_bytes([bytes[0], bytes[1]])) / 32768.)
            .collect();
        let size = original.len() * self.rate as usize / 24_000;
        let samples = (0..size)
            .map(|index| {
                let position = index as f64 * 24_000. / f64::from(self.rate);
                let start = position as usize;
                let fraction = (position - start as f64) as f32;
                original[start] * (1. - fraction)
                    + original[(start + 1).min(original.len() - 1)] * fraction
            })
            .collect::<Vec<_>>();
        if samples.is_empty() {
            return Err("Invalid voice audio.".into());
        }
        let mut queue = self.queue.lock().map_err(|_| "Audio output unavailable.")?;
        if queue.len() >= 2 {
            return Err("Audio playback queue exceeded.".into());
        }
        queue.push_back(PlaybackChunk {
            turn,
            sequence,
            samples,
            position: 0,
        });
        Ok(())
    }
    fn clear(&self) {
        if let Ok(mut queue) = self.queue.lock() {
            queue.clear();
        }
        while self.acks.try_recv().is_ok() {}
    }
}

#[derive(Clone, Deserialize)]
pub(crate) struct VoiceProfile {
    pub id: String,
    pub label: String,
}
#[derive(Clone, Deserialize)]
pub(crate) struct VoiceCatalog {
    pub enabled: bool,
    pub speech_configured: bool,
    pub tts_configured: bool,
    pub voices: Vec<VoiceProfile>,
}
#[derive(Clone)]
pub(crate) struct VoiceOptions {
    pub voice: String,
    pub speed: u16,
    pub volume: u8,
    pub automatic: bool,
    pub retain: bool,
}
impl Default for VoiceOptions {
    fn default() -> Self {
        Self {
            voice: String::new(),
            speed: 100,
            volume: 80,
            automatic: true,
            retain: false,
        }
    }
}

enum Event {
    Status(String),
    Error(String),
    Transcript(String),
    Response(String),
    History,
    Ended,
}
pub(crate) struct VoiceCall {
    stop: Arc<AtomicBool>,
    muted: Arc<AtomicBool>,
    volume: Arc<AtomicU8>,
    commands: mpsc::Sender<&'static str>,
    events: mpsc::Receiver<Event>,
    pub status: String,
    pub error: String,
    pub transcript: String,
    pub response: String,
    pub finished: bool,
}
impl VoiceCall {
    pub(crate) fn start(
        origin: String,
        workspace: String,
        conversation: String,
        profile: String,
        options: VoiceOptions,
        ctx: egui::Context,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let muted = Arc::new(AtomicBool::new(false));
        let volume = Arc::new(AtomicU8::new(options.volume));
        let (commands, receiver) = mpsc::channel();
        let (event_tx, events) = mpsc::channel();
        let flags = CaptureFlags {
            stop: stop.clone(),
            listening: Arc::new(AtomicBool::new(false)),
            muted: muted.clone(),
        };
        let gain = volume.clone();
        thread::spawn(move || {
            let report = |event: Event| {
                let _ = event_tx.send(event);
                ctx.request_repaint();
            };
            let start = json!({"type":"start","workspace":workspace,"conversation":conversation,"profile":profile,"microphone":true,"retain_transcript":options.retain,"voice":options.voice,"automatic":options.automatic,"speed":options.speed});
            if let Err(error) = run(&origin, start, &receiver, flags, gain, &report) {
                report(Event::Error(error));
            }
            report(Event::Ended);
        });
        Self {
            stop,
            muted,
            volume,
            commands,
            events,
            status: "Connecting…".into(),
            error: String::new(),
            transcript: String::new(),
            response: String::new(),
            finished: false,
        }
    }
    pub(crate) fn command(&self, command: &'static str) {
        let _ = self.commands.send(command);
    }
    pub(crate) fn muted(&self) -> bool {
        self.muted.load(Ordering::Relaxed)
    }
    pub(crate) fn toggle_mute(&self) {
        self.muted.fetch_xor(true, Ordering::Relaxed);
    }
    pub(crate) fn set_volume(&self, value: u8) {
        self.volume.store(value, Ordering::Relaxed);
    }
    pub(crate) fn update(&mut self) -> bool {
        let mut refresh = false;
        for event in self.events.try_iter() {
            match event {
                Event::Status(value) => {
                    if value == "thinking" {
                        self.response.clear();
                    }
                    self.status = value;
                }
                Event::Error(error) => self.error = error,
                Event::Transcript(text) => self.transcript = text,
                Event::Response(text) => self.response.push_str(&text),
                Event::History => refresh = true,
                Event::Ended => {
                    self.status = "Call ended.".into();
                    self.finished = true;
                    refresh = true;
                }
            }
        }
        refresh
    }
}
impl Drop for VoiceCall {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn run(
    origin: &str,
    start: Value,
    commands: &mpsc::Receiver<&'static str>,
    flags: CaptureFlags,
    volume: Arc<AtomicU8>,
    report: &impl Fn(Event),
) -> Result<(), String> {
    let authority = origin
        .strip_prefix("http://")
        .ok_or("Voice currently requires a local Core.")?;
    let (mut socket, _) = tungstenite::connect(format!("ws://{authority}/v1/voice/call"))
        .map_err(|_| "Voice is disabled or unavailable on this Core.")?;
    if let MaybeTlsStream::Plain(stream) = socket.get_mut() {
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .map_err(|_| "Voice connection unavailable.")?;
        stream
            .set_write_timeout(Some(Duration::from_secs(2)))
            .map_err(|_| "Voice connection unavailable.")?;
    }
    socket
        .send(Message::Text(start.to_string().into()))
        .map_err(|_| "Voice connection unavailable.")?;
    let ready = socket.read().map_err(|_| "Voice handshake failed.")?;
    let ready: Value =
        serde_json::from_str(ready.to_text().map_err(|_| "Invalid voice response.")?)
            .map_err(|_| "Invalid voice response.")?;
    if ready["type"] != "ready" {
        return Err(format!(
            "Voice could not start: {}",
            ready["code"].as_str().unwrap_or("unavailable")
        ));
    }
    if ready["speech_configured"] != true || ready["tts_configured"] != true {
        return Err("Local voice is not configured on this Core.".into());
    }
    if flags.stop.load(Ordering::Relaxed) {
        return Ok(());
    }
    let stop = flags.stop.clone();
    let listening = flags.listening.clone();
    let output = Playback::new(volume, stop.clone())?;
    let (frames, audio) = mpsc::sync_channel(12);
    let _stream = microphone(frames, flags)?;
    if let MaybeTlsStream::Plain(stream) = socket.get_mut() {
        stream
            .set_read_timeout(Some(Duration::from_millis(20)))
            .map_err(|_| "Voice connection unavailable.")?;
    }
    let mut interrupting = false;
    let mut turn = String::new();
    let automatic = start["automatic"].as_bool().unwrap_or(true);
    let mut ready_for_speech = true;
    listening.store(automatic, Ordering::Relaxed);
    report(Event::Status(
        if automatic {
            "Listening"
        } else {
            "Ready for push-to-talk"
        }
        .into(),
    ));
    while !stop.load(Ordering::Relaxed) {
        for frame in audio.try_iter().take(4) {
            if listening.load(Ordering::Relaxed) {
                socket
                    .send(Message::Binary(frame.into()))
                    .map_err(|_| "Voice connection interrupted.")?;
            }
        }
        for command in commands.try_iter() {
            if command == "start_speech" {
                if ready_for_speech && !automatic {
                    listening.store(true, Ordering::Relaxed);
                    report(Event::Status("Listening".into()));
                }
                continue;
            }
            if matches!(command, "interrupt" | "end_turn") {
                listening.store(false, Ordering::Relaxed);
                ready_for_speech = false;
            }
            if command == "interrupt" {
                interrupting = true;
                output.clear();
                turn.clear();
            }
            socket
                .send(Message::Text(json!({"type":command}).to_string().into()))
                .map_err(|_| "Voice connection interrupted.")?;
        }
        for (played, sequence) in output.acks.try_iter() {
            if !interrupting && played == turn {
                socket
                    .send(Message::Text(
                        json!({"type":"played","turn":played,"sequence":sequence})
                            .to_string()
                            .into(),
                    ))
                    .map_err(|_| "Voice connection interrupted.")?;
            }
        }
        match socket.read() {
            Ok(Message::Text(text)) => {
                let value: Value =
                    serde_json::from_str(&text).map_err(|_| "Invalid voice response.")?;
                match value["type"].as_str() {
                    Some("status") => {
                        let status = value["status"].as_str().unwrap_or("");
                        let ready = status == "listening";
                        ready_for_speech = ready;
                        listening.store(ready && automatic, Ordering::Relaxed);
                        if ready {
                            interrupting = false;
                            turn.clear();
                        }
                        report(Event::Status(
                            if ready && !automatic {
                                "Ready for push-to-talk"
                            } else {
                                status
                            }
                            .into(),
                        ));
                    }
                    Some("transcript") => report(Event::Transcript(
                        value["text"].as_str().unwrap_or("").into(),
                    )),
                    Some("audio") if !interrupting => {
                        let new_turn = value["turn"].as_str().ok_or("Invalid voice response.")?;
                        if !turn.is_empty() && turn != new_turn {
                            output.clear();
                        }
                        turn = new_turn.to_string();
                        let sequence = value["sequence"]
                            .as_u64()
                            .and_then(|value| u32::try_from(value).ok())
                            .ok_or("Invalid voice response.")?;
                        output.enqueue(
                            turn.clone(),
                            sequence,
                            value["audio"].as_str().ok_or("Invalid voice response.")?,
                            value["sample_rate"].as_u64().unwrap_or(0),
                        )?;
                        report(Event::Response(value["text"].as_str().unwrap_or("").into()));
                    }
                    Some("interrupted") => {
                        output.clear();
                        interrupting = true;
                        report(Event::Status("Interrupted".into()));
                        if start["retain_transcript"] == true {
                            report(Event::History);
                        }
                    }
                    Some("completed") => {
                        if start["retain_transcript"] == true {
                            report(Event::History);
                        }
                    }
                    Some("turn_error") => {
                        report(Event::Error(format!("Voice error: {}", value["code"])));
                        if start["retain_transcript"] == true {
                            report(Event::History);
                        }
                    }
                    Some("error") => return Err(format!("Voice error: {}", value["code"])),
                    _ => {}
                }
            }
            Ok(Message::Close(_)) => break,
            Ok(_) => {}
            Err(tungstenite::Error::Io(error))
                if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(_) => return Err("Voice connection interrupted.".into()),
        }
    }
    output.clear();
    let _ = socket.send(Message::Text(json!({"type":"hangup"}).to_string().into()));
    if stop.load(Ordering::Relaxed) {
        return Err("Audio capture or playback stopped.".into());
    }
    Ok(())
}

pub(crate) struct VoicePreview {
    stop: Arc<AtomicBool>,
    events: mpsc::Receiver<String>,
    pub status: String,
}
impl VoicePreview {
    pub(crate) fn start(audio: String, rate: u64, volume: u8) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let (sender, events) = mpsc::channel();
        thread::spawn(move || {
            let result = (|| -> Result<(), String> {
                let output = Playback::new(Arc::new(AtomicU8::new(volume)), flag.clone())?;
                output.enqueue(String::new(), 1, &audio, rate)?;
                let deadline = std::time::Instant::now() + Duration::from_secs(35);
                while !flag.load(Ordering::Relaxed) && std::time::Instant::now() < deadline {
                    match output.acks.recv_timeout(Duration::from_millis(50)) {
                        Ok(_) => return Ok(()),
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                    }
                }
                Err("Voice preview stopped or output unavailable.".into())
            })();
            let _ = sender.send(result.map_or_else(|error| error, |_| "Preview completed.".into()));
        });
        Self {
            stop,
            events,
            status: "Playing voice preview…".into(),
        }
    }
    pub(crate) fn update(&mut self) {
        for status in self.events.try_iter() {
            self.status = status;
        }
    }
}
impl Drop for VoicePreview {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn capture_resamples_and_frames_without_losing_order() {
        let mut resampler = Resampler::new(48_000);
        let mut frames = Vec::new();
        for _ in 0..4_800 {
            resampler.push(0.5, |frame| frames.push(frame));
        }
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].len(), 3_200);
        assert_eq!(i16::from_le_bytes([frames[0][0], frames[0][1]]), 16383);
    }
}
