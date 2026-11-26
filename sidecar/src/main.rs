//! opencode-voicer sidecar: records the microphone, detects the end of a phrase and transcribes it locally.
//!
//! Protocol: one JSON object per line on stdin (requests) and stdout (events). Requests may carry an `id`
//! that is echoed back on the response. Logs go to stderr.
//!
//!   {"cmd":"load","model":"/path/ggml-small.bin","language":"ru","prompt":"..."}  -> {"event":"loaded"}
//!   {"cmd":"mics"}                                                               -> {"event":"mics","mics":[...]}
//!   {"cmd":"start","vad":true,"silence_ms":1200,"mic":"name"}                    -> {"event":"recording"}
//!        …later, unsolicited:  {"event":"speech_end"} | {"event":"no_speech"}
//!   {"cmd":"start","stream":true,"phrase_ms":600}                                -> {"event":"recording"}
//!        …later, unsolicited:  {"event":"partial","text":"…"} once per pause, in order
//!   {"cmd":"stop"}                                                               -> {"event":"transcript","text":...}
//!        (with `stream`, the text is only what was said after the last `partial`)
//!   {"cmd":"cancel"}                                                             -> {"event":"cancelled"}
//!   {"cmd":"status"}                                                             -> {"event":"status",...}
//!   {"cmd":"quit"}

mod audio;
mod stt;
mod vad;

use serde::Deserialize;
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const NO_SPEECH_AFTER: Duration = Duration::from_secs(10);
const MAX_RECORDING: Duration = Duration::from_secs(120);
const MIN_AUDIO_MS: u64 = 300;
const DEFAULT_PHRASE_MS: u32 = 600;
const CONTEXT_CHARS: usize = 200; // how much of the earlier text is shown to whisper as a hint

#[derive(Deserialize, Debug, Default)]
struct Request {
    id: Option<u64>,
    cmd: String,
    model: Option<String>,
    language: Option<String>,
    prompt: Option<String>,
    vad: Option<bool>,
    silence_ms: Option<u32>,
    stream: Option<bool>,
    phrase_ms: Option<u32>,
    mic: Option<String>,
}

enum Msg {
    Request(Request),
    Vad(vad::VadEvent),
    Eof,
}

fn emit(id: Option<u64>, mut value: Value) {
    if let (Some(id), Some(obj)) = (id, value.as_object_mut()) {
        obj.insert("id".to_string(), json!(id));
    }
    let stdout = std::io::stdout();
    let mut out = stdout.lock();
    let _ = writeln!(out, "{value}");
    let _ = out.flush();
}

fn error(id: Option<u64>, message: impl Into<String>) {
    emit(id, json!({ "event": "error", "message": message.into() }));
}

struct Active {
    recorder: audio::Recorder,
    started: Instant,
    vad: bool,
    stream: bool,
    announced_no_speech: bool,
}

enum Kind {
    Partial,
    Final { id: Option<u64> },
}

/// A piece of audio for the worker thread. Jobs run one at a time, in order, so events keep their order.
struct Job {
    audio: Vec<f32>,
    session: u64,
    kind: Kind,
}

struct State {
    settings: Arc<Mutex<stt::Settings>>,
    active: Option<Active>,
    jobs: Option<mpsc::Sender<Job>>,
    pending: Arc<AtomicUsize>, // jobs queued or running
    session: u64,              // id of the latest recording
    live: Arc<AtomicU64>,      // session whose partials may still be reported (0 = none)
}

fn main() {
    let (tx, rx) = mpsc::channel::<Msg>();

    {
        let tx = tx.clone();
        std::thread::spawn(move || {
            for line in std::io::stdin().lock().lines() {
                let Ok(line) = line else { break };
                if line.trim().is_empty() {
                    continue;
                }
                match serde_json::from_str::<Request>(&line) {
                    Ok(req) => {
                        if tx.send(Msg::Request(req)).is_err() {
                            return;
                        }
                    }
                    Err(e) => error(None, format!("could not parse request: {e}")),
                }
            }
            let _ = tx.send(Msg::Eof);
        });
    }

    // Recorder callbacks report VAD events through their own channel; forward them into the main loop.
    let (vad_tx, vad_rx) = mpsc::channel::<vad::VadEvent>();
    {
        let tx = tx.clone();
        std::thread::spawn(move || {
            while let Ok(event) = vad_rx.recv() {
                if tx.send(Msg::Vad(event)).is_err() {
                    return;
                }
            }
        });
    }

    let mut state = State {
        settings: Arc::new(Mutex::new(stt::Settings { language: "ru".into(), prompt: String::new() })),
        active: None,
        jobs: None,
        pending: Arc::new(AtomicUsize::new(0)),
        session: 0,
        live: Arc::new(AtomicU64::new(0)),
    };

    emit(None, json!({ "event": "ready", "version": env!("CARGO_PKG_VERSION") }));

    loop {
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(Msg::Request(req)) => {
                if !handle(&mut state, req, &vad_tx) {
                    return;
                }
            }
            Ok(Msg::Vad(vad::VadEvent::SpeechEnd)) => match state.active.as_ref() {
                Some(a) if a.stream => {
                    let audio = a.recorder.drain();
                    submit(&state, audio, Kind::Partial);
                }
                Some(a) if a.vad => emit(None, json!({ "event": "speech_end" })),
                _ => {}
            },
            Ok(Msg::Eof) => return,
            Err(RecvTimeoutError::Timeout) => tick(&mut state),
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// Periodic checks: give up on silent VAD recordings and cap runaway ones.
fn tick(state: &mut State) {
    let Some(active) = state.active.as_mut() else { return };
    let elapsed = active.started.elapsed();
    if active.vad && !active.announced_no_speech && elapsed > NO_SPEECH_AFTER && !active.recorder.heard_speech() {
        active.announced_no_speech = true;
        emit(None, json!({ "event": "no_speech" }));
    }
    if elapsed > MAX_RECORDING {
        state.active = None;
        emit(None, json!({ "event": "cancelled", "reason": "recording too long" }));
    }
}

/// Returns false when the process should exit.
fn handle(state: &mut State, req: Request, vad_tx: &mpsc::Sender<vad::VadEvent>) -> bool {
    let id = req.id;
    match req.cmd.as_str() {
        "load" => {
            let Some(model) = req.model.as_deref() else {
                error(id, "load: `model` is required");
                return true;
            };
            if let Ok(mut s) = state.settings.lock() {
                if let Some(l) = req.language.as_deref() {
                    s.language = l.to_string();
                }
                if let Some(p) = req.prompt.as_deref() {
                    s.prompt = p.to_string();
                }
            }
            let started = Instant::now();
            match stt::Transcriber::load(model) {
                Ok(t) => {
                    let transcriber = Arc::new(t);
                    let (jobs_tx, jobs_rx) = mpsc::channel::<Job>();
                    let (settings, pending, live) = (state.settings.clone(), state.pending.clone(), state.live.clone());
                    std::thread::spawn(move || worker(jobs_rx, transcriber, settings, pending, live));
                    state.jobs = Some(jobs_tx); // dropping the old sender ends the old worker
                    emit(id, json!({ "event": "loaded", "ms": started.elapsed().as_millis() as u64 }));
                }
                Err(e) => error(id, e),
            }
        }
        "settings" => {
            if let Ok(mut s) = state.settings.lock() {
                if let Some(l) = req.language.as_deref() {
                    s.language = l.to_string();
                }
                if let Some(p) = req.prompt.as_deref() {
                    s.prompt = p.to_string();
                }
            }
            emit(id, json!({ "event": "ok" }));
        }
        "mics" => {
            let mics: Vec<Value> = audio::list_mics().into_iter().map(|m| json!({ "id": m.id, "name": m.name })).collect();
            emit(id, json!({ "event": "mics", "mics": mics }));
        }
        "start" => {
            if state.active.is_some() {
                emit(id, json!({ "event": "recording" }));
                return true;
            }
            if state.pending.load(Ordering::SeqCst) > 0 {
                error(id, "still transcribing the previous phrase");
                return true;
            }
            let stream = req.stream.unwrap_or(false);
            let use_vad = req.vad.unwrap_or(false) && !stream;
            let detector = if stream {
                Some(vad::Vad::phrases(req.phrase_ms.unwrap_or(DEFAULT_PHRASE_MS)))
            } else {
                use_vad.then(|| vad::Vad::new(req.silence_ms.unwrap_or(1200)))
            };
            match audio::Recorder::start(req.mic.as_deref(), detector, vad_tx.clone()) {
                Ok(recorder) => {
                    state.session += 1;
                    state.live.store(state.session, Ordering::SeqCst);
                    state.active = Some(Active { recorder, started: Instant::now(), vad: use_vad, stream, announced_no_speech: false });
                    emit(id, json!({ "event": "recording" }));
                }
                Err(e) => error(id, e),
            }
        }
        "stop" => {
            if state.jobs.is_none() {
                error(id, "model is not loaded (send `load` first)");
                return true;
            }
            let Some(active) = state.active.take() else {
                submit(state, Vec::new(), Kind::Final { id });
                return true;
            };
            // In stream mode the recorder re-arms after each pause, so this says whether the tail has speech.
            let tail_has_speech = !active.stream || active.recorder.heard_speech();
            let mut audio = active.recorder.finish();
            let audio_ms = audio.len() as u64 * 1000 / vad::SAMPLE_RATE as u64;
            if audio_ms < MIN_AUDIO_MS || !tail_has_speech {
                audio.clear();
            }
            submit(state, audio, Kind::Final { id });
        }
        "cancel" => {
            state.active = None;
            state.live.store(0, Ordering::SeqCst); // queued partials of this recording are dropped
            emit(id, json!({ "event": "cancelled" }));
        }
        "status" => {
            let phase = if state.active.is_some() {
                "recording"
            } else if state.pending.load(Ordering::SeqCst) > 0 {
                "transcribing"
            } else {
                "idle"
            };
            emit(id, json!({ "event": "status", "phase": phase, "model_loaded": state.jobs.is_some() }));
        }
        "quit" => return false,
        other => error(id, format!("unknown command: {other}")),
    }
    true
}

/// Queue audio for the worker. Empty audio is allowed: the worker answers it without running whisper,
/// which keeps replies in order behind earlier partials.
fn submit(state: &State, audio: Vec<f32>, kind: Kind) {
    let Some(jobs) = state.jobs.as_ref() else { return };
    state.pending.fetch_add(1, Ordering::SeqCst);
    if jobs.send(Job { audio, session: state.session, kind }).is_err() {
        state.pending.fetch_sub(1, Ordering::SeqCst);
    }
}

fn worker(
    jobs: mpsc::Receiver<Job>,
    transcriber: Arc<stt::Transcriber>,
    settings: Arc<Mutex<stt::Settings>>,
    pending: Arc<AtomicUsize>,
    live: Arc<AtomicU64>,
) {
    let mut session = 0;
    let mut context = String::new(); // what was already said in this recording
    while let Ok(job) = jobs.recv() {
        if job.session != session {
            session = job.session;
            context.clear();
        }
        let partial = matches!(job.kind, Kind::Partial);
        let stale = |live: &AtomicU64| partial && live.load(Ordering::SeqCst) != job.session;
        let audio_ms = job.audio.len() as u64 * 1000 / vad::SAMPLE_RATE as u64;
        let started = Instant::now();
        let result = if job.audio.is_empty() || stale(&live) {
            Ok(String::new())
        } else {
            let (language, prompt) = settings
                .lock()
                .map(|s| (s.language.clone(), s.prompt.clone()))
                .unwrap_or(("ru".into(), String::new()));
            let hint: String = context.chars().rev().take(CONTEXT_CHARS).collect::<Vec<_>>().into_iter().rev().collect();
            let prompt = format!("{prompt} {hint}").trim().to_string();
            transcriber.transcribe(&job.audio, &stt::Settings { language, prompt })
        };
        match (job.kind, result) {
            (Kind::Partial, Ok(text)) => {
                if !text.is_empty() && !stale(&live) {
                    context.push(' ');
                    context.push_str(&text);
                    emit(None, json!({ "event": "partial", "text": text }));
                }
            }
            (Kind::Partial, Err(e)) => error(None, e),
            (Kind::Final { id }, Ok(text)) => emit(
                id,
                json!({ "event": "transcript", "text": text, "ms": started.elapsed().as_millis() as u64, "audio_ms": audio_ms }),
            ),
            (Kind::Final { id }, Err(e)) => error(id, e),
        }
        pending.fetch_sub(1, Ordering::SeqCst);
    }
}
