//! Speech-to-text via whisper.cpp (compiled in with the `stt` feature).

pub struct Settings {
    pub language: String, // "ru", "en", "auto"
    pub prompt: String,
}

#[cfg(feature = "stt")]
mod imp {
    use super::Settings;
    use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters};

    pub struct Transcriber {
        ctx: WhisperContext,
    }

    impl Transcriber {
        pub fn load(model_path: &str) -> Result<Self, String> {
            let ctx = WhisperContext::new_with_params(model_path, WhisperContextParameters::default())
                .map_err(|e| format!("could not load model {model_path}: {e}"))?;
            Ok(Self { ctx })
        }

        pub fn transcribe(&self, audio: &[f32], settings: &Settings) -> Result<String, String> {
            let mut state = self.ctx.create_state().map_err(|e| e.to_string())?;
            let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
            if settings.language == "auto" {
                params.set_language(None);
            } else {
                params.set_language(Some(settings.language.as_str()));
            }
            if !settings.prompt.is_empty() && !settings.prompt.contains('\0') {
                params.set_initial_prompt(&settings.prompt);
            }
            let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).min(8);
            params.set_n_threads(threads as i32);
            params.set_translate(false);
            params.set_no_context(true);
            params.set_print_progress(false);
            params.set_print_realtime(false);
            params.set_print_special(false);
            params.set_print_timestamps(false);
            state.full(params, audio).map_err(|e| e.to_string())?;
            let mut text = String::new();
            for segment in state.as_iter() {
                text.push_str(&segment.to_str_lossy().map_err(|e| e.to_string())?);
            }
            Ok(text.trim().to_string())
        }
    }
}

#[cfg(not(feature = "stt"))]
mod imp {
    use super::Settings;

    pub struct Transcriber;

    impl Transcriber {
        pub fn load(_model_path: &str) -> Result<Self, String> {
            Err("sidecar was built without speech recognition (feature `stt`)".to_string())
        }

        pub fn transcribe(&self, _audio: &[f32], _settings: &Settings) -> Result<String, String> {
            Err("sidecar was built without speech recognition (feature `stt`)".to_string())
        }
    }
}

pub use imp::Transcriber;
