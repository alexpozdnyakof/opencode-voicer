//! Microphone capture: any device format -> mono 16 kHz f32 chunks.

use crate::stt::SAMPLE_RATE;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};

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

/// A live recording: sends 16 kHz mono chunks until dropped.
pub struct Recorder {
    _stream: cpal::Stream,
}

impl Recorder {
    pub fn start(mic: Option<&str>, on_chunk: impl FnMut(Vec<f32>) + Send + 'static) -> Result<Self, String> {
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

        let pipeline = Pipeline { channels: config.channels as usize, resampler: Resampler::new(config.sample_rate.0), on_chunk: Box::new(on_chunk) };

        let stream = match format {
            SampleFormat::F32 => build::<f32>(&device, &config, pipeline),
            SampleFormat::I16 => build::<i16>(&device, &config, pipeline),
            SampleFormat::U16 => build::<u16>(&device, &config, pipeline),
            SampleFormat::I32 => build::<i32>(&device, &config, pipeline),
            other => Err(format!("unsupported microphone sample format {other:?}")),
        }?;
        stream.play().map_err(|e| e.to_string())?;
        Ok(Self { _stream: stream })
    }
}

struct Pipeline {
    channels: usize,
    resampler: Resampler,
    on_chunk: Box<dyn FnMut(Vec<f32>) + Send>,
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
        if !out.is_empty() {
            (self.on_chunk)(out);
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
