//! Native local microphone transport. The stream exists only on an explicit call thread.
use cpal::{
    FromSample, Sample, SampleFormat, SizedSample,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use eframe::egui;
use serde_json::{Value, json};
use std::{
    io::ErrorKind,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};
use tungstenite::{Message, stream::MaybeTlsStream};

const RATE: u32 = 16_000;
const FRAME_SAMPLES: usize = 1_600;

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

fn capture<T: SizedSample + Sample>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    sender: mpsc::SyncSender<Vec<u8>>,
    stopped: Arc<AtomicBool>,
) -> Result<cpal::Stream, String>
where
    f32: FromSample<T>,
{
    let mut resampler = Resampler::new(config.sample_rate);
    let channels = config.channels as usize;
    let on_error = stopped.clone();
    device
        .build_input_stream(
            config,
            move |data: &[T], _| {
                if stopped.load(Ordering::Relaxed) {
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
                            stopped.store(true, Ordering::Relaxed);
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
    stopped: Arc<AtomicBool>,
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
        SampleFormat::F32 => capture::<f32>(&device, config, sender, stopped),
        SampleFormat::I16 => capture::<i16>(&device, config, sender, stopped),
        SampleFormat::U16 => capture::<u16>(&device, config, sender, stopped),
        _ => Err("Unsupported microphone format.".into()),
    }?;
    stream
        .play()
        .map_err(|_| "Microphone could not be started.")?;
    Ok(stream)
}

pub(crate) struct VoiceCall {
    stop: Arc<AtomicBool>,
    commands: mpsc::Sender<&'static str>,
    events: mpsc::Receiver<String>,
    pub(crate) status: String,
}

impl VoiceCall {
    pub(crate) fn start(
        origin: String,
        workspace: String,
        conversation: String,
        profile: String,
        retain_transcript: bool,
        ctx: egui::Context,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let (commands, receiver) = mpsc::channel();
        let (event_tx, events) = mpsc::channel();
        let stopping = stop.clone();
        thread::spawn(move || {
            let report = |value: String| {
                let _ = event_tx.send(value);
                ctx.request_repaint();
            };
            let result = run(
                &origin,
                json!({"type":"start","workspace":workspace,"conversation":conversation,"profile":profile,"microphone":true,"retain_transcript":retain_transcript,"voice":""}),
                &receiver,
                &stopping,
                &report,
            );
            if let Err(error) = result {
                report(error);
            } else {
                report("Call ended.".into());
            }
        });
        Self {
            stop,
            commands,
            events,
            status: "Connecting…".into(),
        }
    }
    pub(crate) fn command(&self, command: &'static str) {
        let _ = self.commands.send(command);
    }
    pub(crate) fn update(&mut self) {
        for status in self.events.try_iter() {
            self.status = status;
        }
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
    stop: &Arc<AtomicBool>,
    report: &impl Fn(String),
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
    if stop.load(Ordering::Relaxed) {
        return Ok(());
    }
    let (frames, audio) = mpsc::sync_channel(12);
    let _stream = microphone(frames, stop.clone())?;
    if let MaybeTlsStream::Plain(stream) = socket.get_mut() {
        stream
            .set_read_timeout(Some(Duration::from_millis(20)))
            .map_err(|_| "Voice connection unavailable.")?;
    }
    report("Listening".into());
    while !stop.load(Ordering::Relaxed) {
        for command in commands.try_iter() {
            socket
                .send(Message::Text(json!({"type":command}).to_string().into()))
                .map_err(|_| "Voice connection interrupted.")?;
        }
        for frame in audio.try_iter().take(4) {
            socket
                .send(Message::Binary(frame.into()))
                .map_err(|_| "Voice connection interrupted.")?;
        }
        match socket.read() {
            Ok(Message::Text(text)) => {
                let value: Value =
                    serde_json::from_str(&text).map_err(|_| "Invalid voice response.")?;
                report(match value["type"].as_str() {
                    Some("captured") => format!("Captured {} samples", value["samples"]),
                    Some("transcript") => value["text"]
                        .as_str()
                        .filter(|text| !text.is_empty())
                        .unwrap_or("No speech detected.")
                        .to_owned(),
                    Some("interrupted") => "Interrupted".into(),
                    Some("error") => return Err(format!("Voice error: {}", value["code"])),
                    _ => "Listening".into(),
                });
            }
            Ok(Message::Close(_)) => break,
            Ok(_) => {}
            Err(tungstenite::Error::Io(error))
                if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(_) => return Err("Voice connection interrupted.".into()),
        }
    }
    let _ = socket.send(Message::Text(json!({"type":"hangup"}).to_string().into()));
    Ok(())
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
