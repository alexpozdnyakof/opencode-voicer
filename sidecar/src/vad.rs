//! Energy-based end-of-phrase detector over 16 kHz mono f32 samples.

pub const SAMPLE_RATE: u32 = 16_000;
const FRAME: usize = 320; // 20 ms
const CALIBRATION_FRAMES: usize = 15; // first 300 ms define the noise floor
const SPEECH_FRAMES: u32 = 8; // 160 ms above threshold counts as speech
const MIN_THRESHOLD: f32 = 350.0 / 32768.0;
const MAX_FLOOR: f32 = 1200.0 / 32768.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VadEvent {
    SpeechEnd,
}

pub struct Vad {
    silence_frames: u32,
    pending: Vec<f32>,
    floor_frames: Vec<f32>,
    threshold: f32,
    loud: u32,
    quiet: u32,
    heard: bool,
    done: bool,
    rearm: bool,
}

impl Vad {
    /// `silence_ms` of quiet after speech ends the phrase, and the detector stops for good.
    pub fn new(silence_ms: u32) -> Self {
        Self::with_rearm(silence_ms, false)
    }

    /// Like `new`, but after each phrase the detector starts over, so a long dictation yields one
    /// `SpeechEnd` per pause. `heard_speech` then describes the phrase in progress.
    pub fn phrases(silence_ms: u32) -> Self {
        Self::with_rearm(silence_ms, true)
    }

    fn with_rearm(silence_ms: u32, rearm: bool) -> Self {
        Self {
            silence_frames: (silence_ms / 20).max(1),
            pending: Vec::with_capacity(FRAME * 2),
            floor_frames: Vec::with_capacity(CALIBRATION_FRAMES),
            threshold: f32::MAX,
            loud: 0,
            quiet: 0,
            heard: false,
            done: false,
            rearm,
        }
    }

    pub fn heard_speech(&self) -> bool {
        self.heard
    }

    pub fn push(&mut self, samples: &[f32]) -> Option<VadEvent> {
        if self.done {
            return None;
        }
        self.pending.extend_from_slice(samples);
        let mut consumed = 0;
        let mut event = None;
        while self.pending.len() - consumed >= FRAME {
            let level = rms(&self.pending[consumed..consumed + FRAME]);
            consumed += FRAME;
            if let Some(e) = self.frame(level) {
                event = Some(e);
                break;
            }
        }
        self.pending.drain(..consumed);
        event
    }

    fn frame(&mut self, level: f32) -> Option<VadEvent> {
        if self.floor_frames.len() < CALIBRATION_FRAMES {
            self.floor_frames.push(level);
            if self.floor_frames.len() == CALIBRATION_FRAMES {
                let mut sorted = self.floor_frames.clone();
                sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                let floor = sorted[CALIBRATION_FRAMES / 2].min(MAX_FLOOR);
                self.threshold = (floor * 3.0).max(MIN_THRESHOLD);
            }
            return None;
        }
        if level > self.threshold {
            self.loud += 1;
            self.quiet = 0;
            if self.loud >= SPEECH_FRAMES {
                self.heard = true;
            }
        } else {
            self.loud = 0;
            if self.heard {
                self.quiet += 1;
                if self.quiet >= self.silence_frames {
                    if self.rearm {
                        self.heard = false;
                        self.loud = 0;
                        self.quiet = 0;
                    } else {
                        self.done = true;
                    }
                    return Some(VadEvent::SpeechEnd);
                }
            }
        }
        None
    }
}

fn rms(frame: &[f32]) -> f32 {
    let sum: f32 = frame.iter().map(|s| s * s).sum();
    (sum / frame.len() as f32).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(ms: usize, amp: f32) -> Vec<f32> {
        (0..ms * 16).map(|i| (i as f32 * 0.3).sin() * amp).collect()
    }

    #[test]
    fn ends_after_speech_then_silence() {
        let mut vad = Vad::new(1200);
        let mut got = None;
        for chunk in [tone(400, 0.001), tone(800, 0.3), tone(1500, 0.001)] {
            for piece in chunk.chunks(160) {
                if let Some(e) = vad.push(piece) {
                    got = Some(e);
                }
            }
        }
        assert_eq!(got, Some(VadEvent::SpeechEnd));
    }

    #[test]
    fn silence_only_never_ends() {
        let mut vad = Vad::new(1200);
        for piece in tone(5000, 0.001).chunks(160) {
            assert_eq!(vad.push(piece), None);
        }
        assert!(!vad.heard_speech());
    }

    #[test]
    fn speech_from_the_first_frame_still_ends() {
        let mut vad = Vad::new(1200);
        let mut got = None;
        for chunk in [tone(1500, 0.3), tone(1500, 0.001)] {
            for piece in chunk.chunks(160) {
                if let Some(e) = vad.push(piece) {
                    got = Some(e);
                }
            }
        }
        assert_eq!(got, Some(VadEvent::SpeechEnd));
    }

    #[test]
    fn phrases_ends_every_pause_and_forgets_the_last_phrase() {
        let mut vad = Vad::phrases(600);
        let mut ends = 0;
        for chunk in [tone(400, 0.001), tone(800, 0.3), tone(900, 0.001), tone(800, 0.3), tone(900, 0.001)] {
            for piece in chunk.chunks(160) {
                if vad.push(piece).is_some() {
                    ends += 1;
                }
            }
        }
        assert_eq!(ends, 2);
        assert!(!vad.heard_speech(), "nothing is being said after the last pause");
    }

    #[test]
    fn phrases_tracks_speech_in_progress() {
        let mut vad = Vad::phrases(600);
        for chunk in [tone(400, 0.001), tone(800, 0.3), tone(900, 0.001), tone(500, 0.3)] {
            for piece in chunk.chunks(160) {
                vad.push(piece);
            }
        }
        assert!(vad.heard_speech());
    }
}
