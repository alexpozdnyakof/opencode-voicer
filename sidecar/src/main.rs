//! opencode-voicer sidecar: records the microphone, detects the end of a phrase and transcribes it locally.
//!
//! Protocol: one JSON object per line on stdin (requests) and stdout (events). Requests may carry an `id`
//! that is echoed back on the response. Logs go to stderr.
//!
//!   {"cmd":"load","model":"/path/ggml-small.bin","language":"ru","prompt":"..."}  -> {"event":"loaded"}
//!   {"cmd":"mics"}                                                               -> {"event":"mics","mics":[...]}
//!   {"cmd":"start","vad":true,"silence_ms":1200,"mic":"name"}                    -> {"event":"recording"}
//!        …later, unsolicited:  {"event":"speech_end"} | {"event":"no_speech"}
//!   {"cmd":"stop"}                                                               -> {"event":"transcript","text":...}
//!   {"cmd":"cancel"}                                                             -> {"event":"cancelled"}
//!   {"cmd":"status"}                                                             -> {"event":"status",...}
//!   {"cmd":"quit"}

mod audio;
mod stt;
mod vad;

use serde::Deserialize;
use serde_json::{json, Value};
use std::io::{BufRead, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const NO_SPEECH_AFTER: Duration = Duration::from_secs(10);
const MAX_RECORDING: Duration = Duration::from_secs(120);
const MIN_AUDIO_MS: u64 = 300;

#[derive(Deserialize, Debug, Default)]
struct Request {
    id: Option<u64>,
    cmd: String,
    model: Option<String>,
    language: Option<String>,
    prompt: Option<String>,
    vad: Option<bool>,
    silence_ms: Option<u32>,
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
    announced_no_speech: bool,
}

struct State {
    transcriber: Option<Arc<stt::Transcriber>>,
    settings: Arc<Mutex<stt::Settings>>,
    active: Option<Active>,
    transcribing: Arc<AtomicBool>,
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
        transcriber: None,
        settings: Arc::new(Mutex::new(stt::Settings { language: "ru".into(), prompt: String::new() })),
        active: None,
        transcribing: Arc::new(AtomicBool::new(false)),
    };

    emit(None, json!({ "event": "ready", "version": env!("CARGO_PKG_VERSION") }));

    loop {
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(Msg::Request(req)) => {
                if !handle(&mut state, req, &vad_tx) {
                    return;
                }
            }
            Ok(Msg::Vad(vad::VadEvent::SpeechEnd)) => {
                if state.active.as_ref().is_some_and(|a| a.vad) {
                    emit(None, json!({ "event": "speech_end" }));
                }
            }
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
                    state.transcriber = Some(Arc::new(t));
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
            if state.transcribing.load(Ordering::SeqCst) {
                error(id, "still transcribing the previous phrase");
                return true;
            }
            let use_vad = req.vad.unwrap_or(false);
            let silence = use_vad.then(|| req.silence_ms.unwrap_or(1200));
            match audio::Recorder::start(req.mic.as_deref(), silence.map(vad::Vad::new), vad_tx.clone()) {
                Ok(recorder) => {
                    state.active = Some(Active { recorder, started: Instant::now(), vad: use_vad, announced_no_speech: false });
                    emit(id, json!({ "event": "recording" }));
                }
                Err(e) => error(id, e),
            }
        }
        "stop" => {
            let Some(active) = state.active.take() else {
                emit(id, json!({ "event": "transcript", "text": "", "ms": 0, "audio_ms": 0 }));
                return true;
            };
            let audio = active.recorder.finish();
            let audio_ms = audio.len() as u64 * 1000 / vad::SAMPLE_RATE as u64;
            if audio_ms < MIN_AUDIO_MS {
                emit(id, json!({ "event": "transcript", "text": "", "ms": 0, "audio_ms": audio_ms }));
                return true;
            }
            let Some(transcriber) = state.transcriber.clone() else {
                error(id, "model is not loaded (send `load` first)");
                return true;
            };
            let settings = state.settings.clone();
            let busy = state.transcribing.clone();
            busy.store(true, Ordering::SeqCst);
            std::thread::spawn(move || {
                let started = Instant::now();
                let snapshot = settings
                    .lock()
                    .map(|s| stt::Settings { language: s.language.clone(), prompt: s.prompt.clone() })
                    .unwrap_or(stt::Settings { language: "ru".into(), prompt: String::new() });
                let result = transcriber.transcribe(&audio, &snapshot);
                busy.store(false, Ordering::SeqCst);
                match result {
                    Ok(text) => emit(
                        id,
                        json!({ "event": "transcript", "text": text, "ms": started.elapsed().as_millis() as u64, "audio_ms": audio_ms }),
                    ),
                    Err(e) => error(id, e),
                }
            });
        }
        "cancel" => {
            state.active = None;
            emit(id, json!({ "event": "cancelled" }));
        }
        "status" => {
            let phase = if state.active.is_some() {
                "recording"
            } else if state.transcribing.load(Ordering::SeqCst) {
                "transcribing"
            } else {
                "idle"
            };
            emit(id, json!({ "event": "status", "phase": phase, "model_loaded": state.transcriber.is_some() }));
        }
        "quit" => return false,
        other => error(id, format!("unknown command: {other}")),
    }
    true
}
