use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::{
    env,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const MAX_SECONDS: usize = 30;

pub struct Recording {
    stream: cpal::Stream,
    samples: Arc<Mutex<Vec<f32>>>,
    error: Arc<Mutex<Option<String>>>,
    rate: u32,
    started: Instant,
}

pub fn assets() -> Option<(PathBuf, PathBuf)> {
    let directory = env::current_exe().ok()?.parent()?.join("models");
    let model = directory.join("en-ru-uk.tzf");
    let vad = directory.join("silero_vad.onnx");
    (model.is_file() && vad.is_file()).then_some((model, vad))
}

impl Recording {
    pub fn start() -> Result<Self, String> {
        let device = cpal::default_host()
            .default_input_device()
            .ok_or("No default microphone is available.")?;
        let supported = device
            .default_input_config()
            .map_err(|error| error.to_string())?;
        let format = supported.sample_format();
        let config: cpal::StreamConfig = supported.into();
        let channels = usize::from(config.channels);
        let rate = config.sample_rate.0;
        if channels == 0 || rate == 0 {
            return Err("Invalid microphone format.".into());
        }
        let limit = rate as usize * MAX_SECONDS;
        let samples = Arc::new(Mutex::new(Vec::with_capacity(limit)));
        let error = Arc::new(Mutex::new(None));
        let stream_error = Arc::clone(&error);
        let on_error = move |failure: cpal::StreamError| {
            if let Ok(mut error) = stream_error.lock() {
                *error = Some(failure.to_string());
            }
        };
        let buffer = Arc::clone(&samples);
        let stream = match format {
            cpal::SampleFormat::F32 => device.build_input_stream(
                &config,
                move |data: &[f32], _| collect(data, &buffer, channels, limit, |sample| sample),
                on_error,
                None,
            ),
            cpal::SampleFormat::I16 => device.build_input_stream(
                &config,
                move |data: &[i16], _| {
                    collect(data, &buffer, channels, limit, |sample| {
                        f32::from(sample) / 32768.0
                    })
                },
                on_error,
                None,
            ),
            cpal::SampleFormat::U16 => device.build_input_stream(
                &config,
                move |data: &[u16], _| {
                    collect(data, &buffer, channels, limit, |sample| {
                        (f32::from(sample) - 32768.0) / 32768.0
                    })
                },
                on_error,
                None,
            ),
            _ => {
                return Err(
                    "This microphone format is unsupported. You can type your answer.".into(),
                );
            }
        }
        .map_err(|error| error.to_string())?;
        stream.play().map_err(|error| error.to_string())?;
        Ok(Self {
            stream,
            samples,
            error,
            rate,
            started: Instant::now(),
        })
    }

    pub fn expired(&self) -> bool {
        self.started.elapsed() >= Duration::from_secs(MAX_SECONDS as u64)
    }

    pub fn stop(self) -> Result<Vec<f32>, String> {
        drop(self.stream);
        if let Some(error) = self.error.lock().map_err(|error| error.to_string())?.take() {
            return Err(error);
        }
        let input = self.samples.lock().map_err(|error| error.to_string())?;
        Ok(resample(&input, self.rate))
    }
}

fn collect<T: Copy>(
    data: &[T],
    buffer: &Mutex<Vec<f32>>,
    channels: usize,
    limit: usize,
    convert: impl Fn(T) -> f32,
) {
    if let Ok(mut buffer) = buffer.lock() {
        let remaining = limit.saturating_sub(buffer.len());
        buffer.extend(
            data.chunks_exact(channels)
                .take(remaining)
                .map(|frame| frame.iter().copied().map(&convert).sum::<f32>() / channels as f32),
        );
    }
}

fn resample(input: &[f32], rate: u32) -> Vec<f32> {
    let ratio = f64::from(rate) / f64::from(tinyasr::SAMPLE_RATE);
    let count = (input.len() as f64 / ratio) as usize;
    (0..count)
        .map(|index| {
            let start = index as f64 * ratio;
            if ratio >= 1.0 {
                let first = start as usize;
                let end = (((index + 1) as f64 * ratio) as usize).min(input.len());
                let window = &input[first..end];
                window.iter().sum::<f32>() / window.len() as f32
            } else {
                let first = start as usize;
                let next = (first + 1).min(input.len() - 1);
                let fraction = start.fract() as f32;
                input[first] * (1.0 - fraction) + input[next] * fraction
            }
        })
        .collect()
}

pub fn transcribe(pcm: Vec<f32>, question: &str) -> Result<String, String> {
    if pcm.len() < 3200 {
        return Err("The recording was too short. Try again or type your answer.".into());
    }
    let (model, vad) = assets().ok_or("TinyASR model files are missing.")?;
    let mut models = tinyasr::Models::load_file(model, vad)?;
    models.set_threads(2);
    let mut transcription = tinyasr::Transcription::new(&models, "en", tinyasr::DEFAULT_BEAM)?;
    if !question.is_empty() {
        transcription.set_context(&[(question, 1.0)], tinyasr::DEFAULT_CONTEXT_SCORE / 2.0);
    }
    transcription.push(&pcm);
    transcription.finish();
    let mut result = String::new();
    for words in transcription {
        for word in words {
            if !result.is_empty() && !word.join {
                result.push(' ');
            }
            result.push_str(&word.text);
        }
    }
    if result.trim().is_empty() {
        return Err("No speech recognized. Try again or type your answer.".into());
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::resample;

    #[test]
    fn converts_common_microphone_rates_to_mono_speech_rate() {
        assert_eq!(resample(&[0.5; 48_000], 48_000), vec![0.5; 16_000]);
        assert_eq!(resample(&[0.5; 8_000], 8_000), vec![0.5; 16_000]);
        assert!(resample(&[], 48_000).is_empty());
    }
}
