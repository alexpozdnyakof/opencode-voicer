//! Microphone capture: any device format -> mono 16 kHz f32, with optional end-of-phrase detection.

use crate::vad::{Vad, VadEvent, SAMPLE_RATE};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

pub struct Mic {
    pub id: String,
    pub name: String,
}

pub fn list_mics() -> Vec<Mic> {
    let host = cpal::default_host();
    host.input_devices()
        .map(|devices| {
            devices
                .filter_map(|d| d.name().ok())
                .map(|name| Mic { id: name.clone(), name })
                .collect()
        })
        .unwrap_or_default()
}

/// A live recording. Dropping it (or calling `finish`) stops the stream.
pub struct Recorder {
    stream: cpal::Stream,
    samples: Arc<Mutex<Vec<f32>>>,
    heard_speech: Arc<Mutex<bool>>,
}

impl Recorder {
    pub fn start(mic: Option<&str>, vad: Option<Vad>, on_vad: Sender<VadEvent>) -> Result<Self, String> {
        let host = cpal::default_host();
        let device = match mic.filter(|m| !m.is_empty() && *m != "default") {
            Some(wanted) => host
                .input_devices()
                .map_err(|e| e.to_string())?
                .find(|d| d.name().map(|n| n == wanted).unwrap_or(false))
                .ok_or_else(|| format!("microphone \"{wanted}\" not found"))?,
            None => host
                .default_input_device()
                .ok_or_else(|| "no default microphone".to_string())?,
        };
        let supported = device.default_input_config().map_err(|e| e.to_string())?;
        let format = supported.sample_format();
        let config: cpal::StreamConfig = supported.into();

        let samples = Arc::new(Mutex::new(Vec::<f32>::with_capacity(SAMPLE_RATE as usize * 20)));
        let heard_speech = Arc::new(Mutex::new(false));
        let pipeline = Pipeline {
            channels: config.channels as usize,
            resampler: Resampler::new(config.sample_rate.0),
            vad,
            samples: samples.clone(),
            heard_speech: heard_speech.clone(),
            on_vad,
        };

        let stream = match format {
            SampleFormat::F32 => build::<f32>(&device, &config, pipeline),
            SampleFormat::I16 => build::<i16>(&device, &config, pipeline),
            SampleFormat::U16 => build::<u16>(&device, &config, pipeline),
            SampleFormat::I32 => build::<i32>(&device, &config, pipeline),
            other => Err(format!("unsupported microphone sample format {other:?}")),
        }?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(Self { stream, samples, heard_speech })
    }

    pub fn heard_speech(&self) -> bool {
        *self.heard_speech.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Take what has been recorded so far (16 kHz mono) and keep recording.
    pub fn drain(&self) -> Vec<f32> {
        let mut guard = self.samples.lock().unwrap_or_else(|e| e.into_inner());
        std::mem::take(&mut *guard)
    }

    /// Stop capturing and return everything not yet drained as 16 kHz mono.
    pub fn finish(self) -> Vec<f32> {
        drop(self.stream);
        let mut guard = self.samples.lock().unwrap_or_else(|e| e.into_inner());
        std::mem::take(&mut *guard)
    }
}

struct Pipeline {
    channels: usize,
    resampler: Resampler,
    vad: Option<Vad>,
    samples: Arc<Mutex<Vec<f32>>>,
    heard_speech: Arc<Mutex<bool>>,
    on_vad: Sender<VadEvent>,
}

impl Pipeline {
    fn push<T: SizedSample>(&mut self, data: &[T])
    where
        f32: FromSample<T>,
    {
        let mono: Vec<f32> = data
            .chunks(self.channels.max(1))
            .map(|frame| frame.iter().map(|s| f32::from_sample(*s)).sum::<f32>() / frame.len() as f32)
            .collect();
        let out = self.resampler.process(&mono);
        if out.is_empty() {
            return;
        }
        if let Some(vad) = self.vad.as_mut() {
            let event = vad.push(&out);
            if let Ok(mut flag) = self.heard_speech.lock() {
                *flag = vad.heard_speech();
            }
            if let Some(event) = event {
                let _ = self.on_vad.send(event);
            }
        }
        if let Ok(mut buf) = self.samples.lock() {
            buf.extend_from_slice(&out);
        }
    }
}

fn build<T>(device: &cpal::Device, config: &cpal::StreamConfig, mut pipeline: Pipeline) -> Result<cpal::Stream, String>
where
    T: SizedSample + Send + 'static,
    f32: FromSample<T>,
{
    device
        .build_input_stream(
            config,
            move |data: &[T], _| pipeline.push(data),
            |err| eprintln!("audio stream error: {err}"),
            None,
        )
        .map_err(|e| e.to_string())
}

/// Streaming linear-interpolation resampler to 16 kHz. Good enough for speech recognition.
struct Resampler {
    ratio: f64, // input samples per output sample
    pos: f64,   // position of the next output sample inside `pending`
    pending: Vec<f32>,
}

impl Resampler {
    fn new(input_rate: u32) -> Self {
        Self { ratio: input_rate as f64 / SAMPLE_RATE as f64, pos: 0.0, pending: Vec::new() }
    }

    fn process(&mut self, input: &[f32]) -> Vec<f32> {
        if (self.ratio - 1.0).abs() < f64::EPSILON {
            return input.to_vec();
        }
        self.pending.extend_from_slice(input);
        let mut out = Vec::with_capacity((input.len() as f64 / self.ratio) as usize + 1);
        while self.pos + 1.0 < self.pending.len() as f64 {
            let i = self.pos.floor() as usize;
            let frac = (self.pos - i as f64) as f32;
            out.push(self.pending[i] * (1.0 - frac) + self.pending[i + 1] * frac);
            self.pos += self.ratio;
        }
        let drop = (self.pos.floor() as usize).min(self.pending.len());
        self.pending.drain(..drop);
        self.pos -= drop as f64;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resamples_48k_to_16k() {
        let mut r = Resampler::new(48_000);
        let input = vec![0.5f32; 48_000];
        let mut total = 0;
        for chunk in input.chunks(480) {
            total += r.process(chunk).len();
        }
        assert!((total as i64 - 16_000).abs() < 8, "got {total}");
    }
}
