//! opencode-voicer sidecar: records the microphone and transcribes it locally with tinyasr.
//!
//! Protocol: one JSON object per line on stdin (requests) and stdout (events). Requests may carry an `id`
//! that is echoed back on the response. Logs go to stderr.
//!
//!   {"cmd":"load","asr_path":"…/en-ru-uk.tzf","vad_path":"…/silero_vad.onnx","language":"ru"}
//!                                                      -> {"event":"loaded"}   (the model itself is read on first use;
//!                                                         add "preload":true to read it now)
//!   {"cmd":"mics"}                                     -> {"event":"mics","mics":[...]}
//!   {"cmd":"start","stream":true,"mic":"name"}         -> {"event":"recording"}
//!        …later, unsolicited:  {"event":"partial","text":"…"} once per finished sentence, in order
//!   {"cmd":"start","vad":true,"silence_ms":1200}       -> {"event":"recording"}
//!        …later, unsolicited:  {"event":"speech_end"} | {"event":"no_speech"}
//!   {"cmd":"stop"}                                     -> {"event":"transcript","text":...}
//!        (with `stream`, the text is only what was said after the last `partial`)
//!   {"cmd":"cancel"}                                   -> {"event":"cancelled"}
//!   {"cmd":"settings","language":"en"}                 -> {"event":"ok"}
//!   {"cmd":"status"}                                   -> {"event":"status",...}
//!   {"cmd":"quit"}
//!
//! The model is dropped after `idle_s` seconds (default 300) without a recording and read again on the next
//! `start`, so windows that are not dictating hold no memory.

mod audio;
mod stt;

use serde::Deserialize;
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::Arc;
use std::time::{Duration, Instant};

const MAX_RECORDING: Duration = Duration::from_secs(120);
const DEFAULT_IDLE_S: u64 = 300;

#[derive(Deserialize, Debug, Default)]
struct Request {
    id: Option<u64>,
    cmd: String,
    asr_path: Option<String>,
    vad_path: Option<String>,
    language: Option<String>,
    preload: Option<bool>,
    idle_s: Option<u64>,
    vad: Option<bool>,
    silence_ms: Option<u32>,
    stream: Option<bool>,
    mic: Option<String>,
}

enum Msg {
    Request(Request),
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

struct Config {
    asr_path: String,
    vad_path: String,
    language: String,
    idle: Duration,
}

struct Active {
    _recorder: audio::Recorder,
    input: mpsc::Sender<stt::Input>,
    started: Instant,
}

struct State {
    config: Option<Config>,
    engine: Option<Arc<stt::Engine>>,
    last_used: Instant,
    active: Option<Active>,
    running: Arc<AtomicUsize>, // recognition threads still working (one lingers after `stop` until the text is ready)
}

fn main() {
    let (tx, rx) = mpsc::channel::<Msg>();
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

    let mut state = State { config: None, engine: None, last_used: Instant::now(), active: None, running: Arc::new(AtomicUsize::new(0)) };

    emit(None, json!({ "event": "ready", "version": env!("CARGO_PKG_VERSION") }));

    loop {
        match rx.recv_timeout(Duration::from_millis(250)) {
            Ok(Msg::Request(req)) => {
                if !handle(&mut state, req) {
                    return;
                }
            }
            Ok(Msg::Eof) => return,
            Err(RecvTimeoutError::Timeout) => tick(&mut state),
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// Periodic checks: cap runaway recordings and drop the model after a long idle spell.
fn tick(state: &mut State) {
    if let Some(active) = state.active.as_ref() {
        if active.started.elapsed() > MAX_RECORDING {
            cancel(state);
            emit(None, json!({ "event": "cancelled", "reason": "recording too long" }));
        }
        return;
    }
    let busy = state.running.load(Ordering::SeqCst) > 0;
    let idle = state.config.as_ref().map(|c| c.idle).unwrap_or(Duration::from_secs(DEFAULT_IDLE_S));
    if state.engine.is_some() && !busy && state.last_used.elapsed() > idle {
        state.engine = None;
        emit(None, json!({ "event": "unloaded" }));
    }
}

fn cancel(state: &mut State) {
    if let Some(active) = state.active.take() {
        let _ = active.input.send(stt::Input::Cancel);
    }
}

/// Reads the model if it is not in memory.
fn engine(state: &mut State) -> Result<Arc<stt::Engine>, String> {
    if let Some(engine) = state.engine.as_ref() {
        return Ok(engine.clone());
    }
    let config = state.config.as_ref().ok_or("model is not configured (send `load` first)")?;
    let engine = Arc::new(stt::Engine::load(&config.asr_path, &config.vad_path)?);
    state.engine = Some(engine.clone());
    Ok(engine)
}

/// Returns false when the process should exit.
fn handle(state: &mut State, req: Request) -> bool {
    let id = req.id;
    match req.cmd.as_str() {
        "load" => {
            let (Some(asr_path), Some(vad_path)) = (req.asr_path, req.vad_path) else {
                error(id, "load: `asr_path` and `vad_path` are required");
                return true;
            };
            let language = req.language.unwrap_or_else(|| "ru".into());
            let idle = Duration::from_secs(req.idle_s.unwrap_or(DEFAULT_IDLE_S));
            let changed = state.config.as_ref().map(|c| c.asr_path != asr_path || c.vad_path != vad_path).unwrap_or(false);
            if changed {
                state.engine = None;
            }
            state.config = Some(Config { asr_path, vad_path, language, idle });
            let started = Instant::now();
            if req.preload.unwrap_or(false) {
                if let Err(e) = engine(state) {
                    return error_and_continue(id, e);
                }
                state.last_used = Instant::now();
            }
            emit(id, json!({ "event": "loaded", "ms": started.elapsed().as_millis() as u64 }));
        }
        "settings" => {
            if let (Some(config), Some(language)) = (state.config.as_mut(), req.language) {
                config.language = language;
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
            if state.engine.is_none() {
                emit(None, json!({ "event": "loading" }));
            }
            let engine = match engine(state) {
                Ok(e) => e,
                Err(e) => return error_and_continue(id, e),
            };
            let language = state.config.as_ref().map(|c| c.language.clone()).unwrap_or_else(|| "ru".into());
            let languages = match engine.resolve_language(&language) {
                Ok(l) => l,
                Err(e) => return error_and_continue(id, e),
            };
            let stream = req.stream.unwrap_or(false);
            let run = stt::Run {
                languages,
                stream,
                silence_ms: (!stream && req.vad.unwrap_or(false)).then(|| req.silence_ms.unwrap_or(1200)),
            };
            let (input_tx, input_rx) = mpsc::channel::<stt::Input>();
            let chunk_tx = input_tx.clone();
            let recorder = match audio::Recorder::start(req.mic.as_deref(), move |chunk| {
                let _ = chunk_tx.send(stt::Input::Audio(chunk));
            }) {
                Ok(r) => r,
                Err(e) => return error_and_continue(id, e),
            };
            let running = state.running.clone();
            running.fetch_add(1, Ordering::SeqCst);
            std::thread::spawn(move || {
                stt::recognize(&engine, run, input_rx, report);
                running.fetch_sub(1, Ordering::SeqCst);
            });
            state.active = Some(Active { _recorder: recorder, input: input_tx, started: Instant::now() });
            state.last_used = Instant::now();
            emit(id, json!({ "event": "recording" }));
        }
        "stop" => {
            state.last_used = Instant::now();
            match state.active.take() {
                Some(Active { _recorder, input, .. }) => {
                    drop(_recorder); // no more audio after this point
                    let _ = input.send(stt::Input::Stop { id });
                }
                None => emit(id, json!({ "event": "transcript", "text": "", "ms": 0, "audio_ms": 0 })),
            }
        }
        "cancel" => {
            cancel(state);
            state.last_used = Instant::now();
            emit(id, json!({ "event": "cancelled" }));
        }
        "status" => {
            let phase = if state.active.is_some() {
                "recording"
            } else if state.running.load(Ordering::SeqCst) > 0 {
                "transcribing"
            } else {
                "idle"
            };
            emit(id, json!({ "event": "status", "phase": phase, "model_loaded": state.engine.is_some() }));
        }
        "quit" => return false,
        other => error(id, format!("unknown command: {other}")),
    }
    true
}

fn error_and_continue(id: Option<u64>, message: String) -> bool {
    error(id, message);
    true
}

fn report(output: stt::Output) {
    match output {
        stt::Output::Partial(text) => emit(None, json!({ "event": "partial", "text": text })),
        stt::Output::SpeechEnd => emit(None, json!({ "event": "speech_end" })),
        stt::Output::NoSpeech => emit(None, json!({ "event": "no_speech" })),
        stt::Output::Done { id, text, audio_ms, ms } => {
            emit(id, json!({ "event": "transcript", "text": text, "ms": ms, "audio_ms": audio_ms }))
        }
    }
}
