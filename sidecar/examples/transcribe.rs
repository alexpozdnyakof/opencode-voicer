//! Development tool: feed WAV files through the engine the way the sidecar does and print the events.
//!
//!   cargo run --release --example transcribe -- <asr.tzf> <vad.onnx> <language> <file.wav>...
//!
//! Files must be 16 kHz mono 16-bit PCM (`ffmpeg -ar 16000 -ac 1 -c:a pcm_s16le`).

#[path = "../src/stt.rs"]
mod stt;

use std::sync::mpsc;
use std::time::Instant;

fn read_wav(path: &str) -> Result<Vec<f32>, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    let at = bytes.windows(4).position(|w| w == b"data").ok_or(format!("{path}: no data chunk"))?;
    Ok(bytes[at + 8..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 4 {
        eprintln!("usage: transcribe <asr.tzf> <vad.onnx> <language> <file.wav>...");
        std::process::exit(2);
    }
    let started = Instant::now();
    let engine = stt::Engine::load(&args[0], &args[1]).unwrap_or_else(|e| panic!("{e}"));
    println!("{{\"load_ms\":{}}}", started.elapsed().as_millis());
    let languages = engine.resolve_language(&args[2]).unwrap_or_else(|e| panic!("{e}"));
    for path in &args[3..] {
        let audio = read_wav(path).unwrap_or_else(|e| panic!("{e}"));
        let (tx, rx) = mpsc::channel();
        for chunk in audio.chunks(320) {
            tx.send(stt::Input::Audio(chunk.to_vec())).unwrap();
        }
        tx.send(stt::Input::Stop { id: None }).unwrap();
        let run = stt::Run { languages: languages.clone(), stream: false, silence_ms: None };
        let started = Instant::now();
        stt::recognize(&engine, run, rx, |out| {
            if let stt::Output::Done { text, audio_ms, .. } = out {
                println!(
                    "{}",
                    serde_json::json!({ "file": path, "audio_ms": audio_ms, "ms": started.elapsed().as_millis() as u64, "text": text })
                );
            }
        });
    }
}
