//! Speech-to-text with tinyasr: one loaded model, one recognition session per recording.

use std::sync::mpsc::Receiver;
use tinyasr::{Event, Files, Models, Options, Session, Vad, VadState, Word};

pub const SAMPLE_RATE: usize = 16_000;
const GATE_CHUNK: usize = 512; // Silero VAD frame
const SPEECH_PROBABILITY: f32 = 0.5;
const NO_SPEECH_AFTER_SAMPLES: usize = 10 * SAMPLE_RATE;

/// The loaded models. Read-only, so one instance serves every recording (and every thread).
pub struct Engine {
    models: Models,
    gate: Vad, // a second Silero VAD, used to end a toggle-mode recording after a pause
}

impl Engine {
    pub fn load(asr_path: &str, vad_path: &str) -> Result<Self, String> {
        let asr = std::fs::read(asr_path).map_err(|e| format!("could not read {asr_path}: {e}"))?;
        let vad = std::fs::read(vad_path).map_err(|e| format!("could not read {vad_path}: {e}"))?;
        let models = Models::load(Files { asr: &asr, vad: &vad }).map_err(|e| format!("could not load the model: {e}"))?;
        let gate = Vad::from_onnx(&vad).map_err(|e| format!("could not load the voice detector: {e}"))?;
        Ok(Self { models, gate })
    }

    pub fn languages(&self) -> Vec<String> {
        self.models.langs().into_iter().map(String::from).collect()
    }

    /// Language codes to recognize in: one, or several separated by commas (the model picks per sentence).
    pub fn resolve_language(&self, language: &str) -> Result<Vec<String>, String> {
        let known = self.languages();
        let mut wanted = Vec::new();
        for code in language.split(',').map(str::trim).filter(|c| !c.is_empty()) {
            match known.iter().find(|k| k.eq_ignore_ascii_case(code)) {
                Some(found) => wanted.push(found.clone()),
                None => return Err(format!("language \"{code}\" is not in this model (available: {})", known.join(", "))),
            }
        }
        if wanted.is_empty() {
            return Err("no language given".to_string());
        }
        Ok(wanted)
    }
}

pub enum Input {
    Audio(Vec<f32>),
    Stop { id: Option<u64> },
    Cancel,
}

pub enum Output {
    /// A finished sentence, reported while recording (stream mode).
    Partial(String),
    /// Toggle mode: the speaker has been quiet long enough.
    SpeechEnd,
    NoSpeech,
    /// The recording is over; `text` is what was not reported as a partial.
    Done { id: Option<u64>, text: String, audio_ms: u64, ms: u64 },
}

pub struct Run {
    pub languages: Vec<String>,
    pub stream: bool,
    /// Toggle mode: report `SpeechEnd` after this much quiet following speech.
    pub silence_ms: Option<u32>,
}

/// Runs one recording to its end on the calling thread: audio in, events out.
pub fn recognize(engine: &Engine, run: Run, input: Receiver<Input>, mut out: impl FnMut(Output)) {
    let languages: Vec<&str> = run.languages.iter().map(String::as_str).collect();
    let mut session = Session::new(&engine.models, &languages, Options::default());
    let mut gate = Gate::new(&engine.gate, run.silence_ms);
    let mut everything = String::new();
    let mut samples = 0usize;

    while let Ok(item) = input.recv() {
        match item {
            Input::Audio(chunk) => {
                samples += chunk.len();
                for event in session.push(&chunk) {
                    if let Event::Commit(words) = event {
                        let text = join(&words);
                        if run.stream {
                            if !text.is_empty() {
                                out(Output::Partial(text));
                            }
                        } else {
                            append(&mut everything, &text);
                        }
                    }
                }
                if !run.stream {
                    match gate.push(&chunk, samples) {
                        Some(Gated::SpeechEnd) => out(Output::SpeechEnd),
                        Some(Gated::NoSpeech) => out(Output::NoSpeech),
                        None => {}
                    }
                }
            }
            Input::Stop { id } => {
                let started = std::time::Instant::now();
                let mut tail = String::new();
                for event in session.finish() {
                    if let Event::Commit(words) = event {
                        append(&mut tail, &join(&words));
                    }
                }
                let text = if run.stream {
                    tail
                } else {
                    append(&mut everything, &tail);
                    everything
                };
                out(Output::Done { id, text, audio_ms: (samples * 1000 / SAMPLE_RATE) as u64, ms: started.elapsed().as_millis() as u64 });
                return;
            }
            Input::Cancel => return,
        }
    }
}

fn append(into: &mut String, text: &str) {
    if text.is_empty() {
        return;
    }
    if !into.is_empty() {
        into.push(' ');
    }
    into.push_str(text);
}

fn join(words: &[Word]) -> String {
    let mut text = String::new();
    for word in words {
        if !text.is_empty() && !word.join {
            text.push(' ');
        }
        text.push_str(&word.text);
    }
    text.trim().to_string()
}

enum Gated {
    SpeechEnd,
    NoSpeech,
}

/// Silero-based end-of-phrase detection for toggle mode: quiet after speech ends it.
struct Gate<'a> {
    vad: &'a Vad,
    state: VadState,
    pending: Vec<f32>,
    silence_samples: Option<usize>, // None: not asked to end the recording
    quiet: usize,
    heard: bool,
    reported: bool,
}

impl<'a> Gate<'a> {
    fn new(vad: &'a Vad, silence_ms: Option<u32>) -> Self {
        Self {
            vad,
            state: VadState::new(),
            pending: Vec::new(),
            silence_samples: silence_ms.map(|ms| ms as usize * SAMPLE_RATE / 1000),
            quiet: 0,
            heard: false,
            reported: false,
        }
    }

    fn push(&mut self, chunk: &[f32], total_samples: usize) -> Option<Gated> {
        let silence = self.silence_samples?;
        self.pending.extend_from_slice(chunk);
        while self.pending.len() >= GATE_CHUNK {
            let frame: Vec<f32> = self.pending.drain(..GATE_CHUNK).collect();
            if self.vad.chunk(&mut self.state, &frame) > SPEECH_PROBABILITY {
                self.heard = true;
                self.quiet = 0;
                self.reported = false;
            } else {
                self.quiet += GATE_CHUNK;
            }
        }
        if self.reported {
            return None;
        }
        if self.heard && self.quiet >= silence {
            self.reported = true;
            return Some(Gated::SpeechEnd);
        }
        if !self.heard && total_samples > NO_SPEECH_AFTER_SAMPLES {
            self.reported = true;
            return Some(Gated::NoSpeech);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(text: &str, join: bool) -> Word {
        Word { text: text.into(), start: 0.0, end: 0.0, join }
    }

    #[test]
    fn joins_words_with_spaces_except_where_marked() {
        let words = [word("Привет,", false), word("мир", false), word("!", true)];
        assert_eq!(join(&words[..]), "Привет, мир!");
    }

    #[test]
    fn append_separates_with_one_space() {
        let mut text = String::new();
        append(&mut text, "");
        append(&mut text, "one");
        append(&mut text, "two");
        assert_eq!(text, "one two");
    }
}
