//! Sentence-level speech synthesis from actual provider stream events.
use crate::{chat::Chat, speech_worker::SpeechWorker};
use futures_util::StreamExt;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use xanode_core::{
    provider::GenerationEvent,
    store::{Message, Turn},
    voice::VoiceProfile,
};

pub(crate) struct VoicePrompt {
    pub conversation: String,
    pub profile: String,
    pub transcript: String,
    pub history: Vec<Message>,
    pub retained: Option<Turn>,
    pub output_tokens: usize,
    pub voice: VoiceProfile,
    pub speed: u16,
}

pub(crate) struct SpeechChunk {
    pub sequence: u32,
    pub text: String,
    pub audio: String,
}

struct Sentences(String);

impl Sentences {
    fn next(&mut self, finished: bool) -> Option<String> {
        let mut last_space = None;
        let mut end = None;
        for (index, ch) in self.0.char_indices() {
            if ch.is_whitespace() {
                last_space = Some(index + ch.len_utf8());
            }
            if (matches!(ch, '.' | '!' | '?' | '\n') && index >= 7) || index >= 180 {
                end = Some(if index >= 180 {
                    last_space.filter(|value| *value > 0).unwrap_or(index)
                } else {
                    index + ch.len_utf8()
                });
                break;
            }
        }
        let end = end.or_else(|| (finished && !self.0.is_empty()).then_some(self.0.len()))?;
        let value: String = self.0.drain(..end).collect();
        Some(value)
    }
}

pub(crate) async fn produce(
    chat: Chat,
    mut worker: SpeechWorker,
    prompt: VoicePrompt,
    output: mpsc::Sender<SpeechChunk>,
    cancel: CancellationToken,
) -> (SpeechWorker, Result<(), &'static str>) {
    let result=async {
        let _guard=chat.voice_inference_guard(&cancel).await?;
        let mut stream=chat.voice_stream(&prompt,&cancel).await?;
        let mut buffer=Sentences(String::new());
        let mut sequence=0;
        let mut limit_reached=false;
        loop {
            let event=tokio::select! { biased; _=cancel.cancelled()=>return Err("interrupted"), event=stream.next()=>event };
            let finished=event.is_none();
            match event {
                Some(Ok(GenerationEvent::Text(delta)))=>buffer.0.push_str(&delta),
                Some(Ok(GenerationEvent::Usage(usage)))=>limit_reached|=usage.completion_reason.as_deref().is_some_and(|reason|matches!(reason,"length"|"context_length"|"max_tokens")),
                Some(Ok(GenerationEvent::ToolCalls(_)))=>return Err("unsupported_voice_tool"),
                Some(Ok(_))|None=>{},
                Some(Err(error))=>return Err(error.code()),
            }
            while let Some(text)=buffer.next(finished) {
                if text.trim().is_empty(){continue;}
                sequence+=1;
                if sequence>64{return Err("voice_turn_limit");}
                let audio=worker.synthesize(text.trim(),&prompt.voice,prompt.speed,&cancel).await?;
                tokio::select! { biased; _=cancel.cancelled()=>return Err("interrupted"), sent=output.send(SpeechChunk{sequence,text,audio})=>sent.map_err(|_|"disconnected")?, }
            }
            if finished{break;}
        }
        if sequence==0{return Err("empty_response");}
        if limit_reached{return Err("generation_limit");}
        Ok(())
    }.await;
    (worker, result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sentences_preserve_unicode_and_bound_unpunctuated_output() {
        let mut buffer = Sentences("Hola, ¿cómo estás? Todo bien.".into());
        assert_eq!(buffer.next(false).as_deref(), Some("Hola, ¿cómo estás?"));
        assert_eq!(buffer.next(true).as_deref(), Some(" Todo bien."));
        let original = "á".repeat(200);
        let mut buffer = Sentences(original.clone());
        let first = buffer.next(false).unwrap();
        assert!(first.len() <= 180);
        assert_eq!(first + &buffer.0, original);
    }
}
