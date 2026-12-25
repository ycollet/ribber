use std::{
    cell::RefCell,
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use boa_engine::{Context, JsData, JsNativeError, JsString, JsValue, NativeFunction, js_string};
use boa_gc::{Finalize, Trace};

use crate::engine::{AudioCommand, MAX_SYNTHS, SampleData};

const BANK_BYTES: usize = 32 * 1024 * 1024;
const EVALUATION_BYTES: usize = 64 * 1024 * 1024;

#[derive(Default)]
struct Loader {
    base_dir: PathBuf,
    samples: HashMap<PathBuf, Arc<SampleData>>,
    bytes: usize,
}

#[derive(Trace, Finalize, JsData)]
struct Host {
    #[unsafe_ignore_trace]
    loader: RefCell<Loader>,
}

pub(crate) fn register(context: &mut Context) -> Result<(), String> {
    context.insert_data(Host {
        loader: RefCell::new(Loader {
            base_dir: PathBuf::from("."),
            ..Loader::default()
        }),
    });
    context
        .register_global_builtin_callable(
            js_string!("__ribberSampleFiles"),
            2,
            NativeFunction::from_fn_ptr(|_, args, context| {
                let source = args
                    .first()
                    .ok_or_else(|| {
                        JsNativeError::typ().with_message("Local sample paths are required")
                    })?
                    .to_string(context)?
                    .to_std_string_escaped();
                let paths: Vec<PathBuf> = serde_json::from_str(&source)
                    .map_err(|error| JsNativeError::typ().with_message(error.to_string()))?;
                let listing = args.get(1).is_some_and(JsValue::to_boolean);
                let mut loader = context
                    .get_data::<Host>()
                    .expect("sample host")
                    .loader
                    .borrow_mut();
                let paths = resolve(&loader.base_dir, paths, listing)
                    .map_err(|error| JsNativeError::typ().with_message(error))?;
                if !listing {
                    let mut bank: Vec<(PathBuf, Arc<SampleData>)> = Vec::with_capacity(paths.len());
                    let mut bytes = 0;
                    for path in &paths {
                        let data = match loader.samples.get(path).or_else(|| {
                            bank.iter()
                                .find(|(key, _)| key == path)
                                .map(|(_, data)| data)
                        }) {
                            Some(data) => data.clone(),
                            None => load_sample(path)
                                .map_err(|error| JsNativeError::typ().with_message(error))?,
                        };
                        bytes += data.samples.len() * size_of::<f32>();
                        if bytes > BANK_BYTES {
                            return Err(JsNativeError::range()
                                .with_message("Sample banks may decode at most 32 MiB")
                                .into());
                        }
                        bank.push((path.clone(), data));
                    }
                    if loader.bytes + bytes > EVALUATION_BYTES {
                        return Err(JsNativeError::range()
                            .with_message("Sample loading may decode at most 64 MiB per evaluation")
                            .into());
                    }
                    loader.bytes += bytes;
                    loader.samples.extend(bank);
                }
                let result = serde_json::to_string(&paths)
                    .map_err(|error| JsNativeError::typ().with_message(error.to_string()))?;
                Ok(JsValue::from(JsString::from(result)))
            }),
        )
        .map_err(|error| format!("Cannot initialize sample loading: {error}"))?;
    context
        .register_global_builtin_callable(
            js_string!("__ribberRemoteSamples"),
            3,
            NativeFunction::from_fn_ptr(|_, args, context| {
                let text = |index: usize, context: &mut Context| {
                    args.get(index)
                        .ok_or_else(|| {
                            JsNativeError::typ()
                                .with_message("Remote sample arguments are required")
                        })?
                        .to_string(context)
                        .map(|v| v.to_std_string_escaped())
                };
                let source = text(0, context)?;
                let options = text(1, context)?;
                let kind = text(2, context)?;
                let parse = |value: &str| {
                    serde_json::from_str::<serde_json::Value>(value)
                        .map_err(|e| JsNativeError::typ().with_message(e.to_string()))
                };
                let query = if kind == "url" {
                    crate::remote_samples::Query::Url {
                        url: parse(&source)?
                            .as_str()
                            .ok_or_else(|| JsNativeError::typ().with_message("URL must be text"))?
                            .into(),
                    }
                } else {
                    crate::remote_samples::freesound(parse(&source)?, parse(&options)?)
                        .map_err(|e| JsNativeError::typ().with_message(e))?
                };
                query
                    .validate()
                    .map_err(|e| JsNativeError::typ().with_message(e))?;
                let cached = crate::remote_samples::Cache::default_cache()
                    .lookup(&query)
                    .map_err(|e| JsNativeError::typ().with_message(e))?;
                let files = cached.map(|(_, paths)| paths);
                let result =
                    serde_json::to_string(&serde_json::json!({"query":query,"files":files}))
                        .map_err(|e| JsNativeError::typ().with_message(e.to_string()))?;
                Ok(JsValue::from(JsString::from(result)))
            }),
        )
        .map_err(|e| format!("Cannot initialize remote sample cache: {e}"))
}

pub(crate) fn set_base_dir(context: &Context, path: PathBuf) {
    context
        .get_data::<Host>()
        .expect("sample host")
        .loader
        .borrow_mut()
        .base_dir = path;
}

pub(crate) fn begin(context: &Context) {
    let mut loader = context
        .get_data::<Host>()
        .expect("sample host")
        .loader
        .borrow_mut();
    loader.samples.clear();
    loader.bytes = 0;
}

pub(crate) fn prepared(context: &Context, path: &Path) -> Option<Arc<SampleData>> {
    context
        .get_data::<Host>()
        .expect("sample host")
        .loader
        .borrow()
        .samples
        .get(path)
        .cloned()
}

pub(crate) fn validate_batch(commands: &[AudioCommand]) -> Result<(), &'static str> {
    let mut banks = [0; MAX_SYNTHS];
    let mut total = 0;
    for command in commands {
        match command {
            AudioCommand::Create { id, .. } => banks[*id] = 0,
            AudioCommand::Clear => banks.fill(0),
            AudioCommand::Sample { id, data } | AudioCommand::SampleSlot { id, data, .. } => {
                let bytes = data.samples.len() * size_of::<f32>();
                banks[*id] += bytes;
                total += bytes;
                if banks[*id] > BANK_BYTES || total > EVALUATION_BYTES {
                    return Err("Sample loading exceeds 32 MiB per bank or 64 MiB per evaluation");
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn resolve(base: &Path, paths: Vec<PathBuf>, listing: bool) -> Result<Vec<PathBuf>, String> {
    if paths.is_empty() || paths.len() > 8 {
        return Err("Sampler expects one to eight local WAV paths".into());
    }
    let mut files = Vec::new();
    for path in paths {
        let text = path.to_string_lossy();
        if text.is_empty() || text.len() > 4096 || text.contains("://") {
            return Err("Sampler requires local paths; network loading is disabled".into());
        }
        let path = if path.is_absolute() {
            path
        } else {
            base.join(path)
        };
        let path = fs::canonicalize(&path)
            .map_err(|error| format!("Cannot read sample {}: {error}", path.display()))?;
        let metadata = fs::metadata(&path)
            .map_err(|error| format!("Cannot read sample {}: {error}", path.display()))?;
        if metadata.is_dir() {
            let mut directory = Vec::new();
            for (index, entry) in fs::read_dir(&path)
                .map_err(|error| format!("Cannot list samples: {error}"))?
                .take(257)
                .enumerate()
            {
                if index >= 256 {
                    return Err("Sample directories may contain at most 256 entries".into());
                }
                let entry = entry.map_err(|error| format!("Cannot list samples: {error}"))?;
                if listing
                    || entry
                        .path()
                        .extension()
                        .is_some_and(|extension| extension.eq_ignore_ascii_case("wav"))
                {
                    directory.push(entry.path());
                }
                if files.len() + directory.len() > if listing { 256 } else { 8 } {
                    return Err(
                        "Sample directories exceed the listing or eight-file bank limit".into(),
                    );
                }
            }
            directory.sort();
            files.extend(directory);
        } else {
            files.push(path);
        }
    }
    if files.is_empty() || !listing && files.len() > 8 {
        return Err("Sample banks require one to eight WAV files".into());
    }
    Ok(files)
}

pub(crate) fn load_sample(path: &Path) -> Result<Arc<SampleData>, String> {
    let metadata = fs::metadata(path)
        .map_err(|error| format!("Cannot read sample {}: {error}", path.display()))?;
    if !metadata.is_file() || metadata.len() > 8 * 1024 * 1024 {
        return Err("Samples must be regular WAV files no larger than 8 MiB".into());
    }
    let mut reader = hound::WavReader::open(path)
        .map_err(|error| format!("Cannot decode sample {}: {error}", path.display()))?;
    let spec = reader.spec();
    if !(1..=2).contains(&spec.channels)
        || !(8_000..=384_000).contains(&spec.sample_rate)
        || reader.duration() < 2
        || reader.duration() > spec.sample_rate * 10
    {
        return Err(
            "Samples require 1 or 2 channels, 8000-384000 Hz, and a duration up to 10 seconds"
                .into(),
        );
    }
    let raw: Vec<f32> = match (spec.sample_format, spec.bits_per_sample) {
        (hound::SampleFormat::Float, 32) => reader
            .samples::<f32>()
            .collect::<Result<_, _>>()
            .map_err(|error| format!("Invalid float WAV sample: {error}"))?,
        (hound::SampleFormat::Int, 8 | 16 | 24 | 32) => {
            let divisor = 2.0_f64.powi(i32::from(spec.bits_per_sample) - 1);
            reader
                .samples::<i32>()
                .map(|sample| sample.map(|value| (f64::from(value) / divisor) as f32))
                .collect::<Result<_, _>>()
                .map_err(|error| format!("Invalid integer WAV sample: {error}"))?
        }
        _ => return Err("Samples support PCM 8/16/24/32-bit or float32 WAV".into()),
    };
    if raw.iter().any(|sample| !sample.is_finite()) {
        return Err("WAV sample contains non-finite audio".into());
    }
    let samples = raw
        .chunks(usize::from(spec.channels))
        .map(|frame| {
            (frame.iter().map(|sample| f64::from(*sample)).sum::<f64>() / f64::from(spec.channels))
                as f32
        })
        .collect::<Vec<_>>()
        .into_boxed_slice();
    Ok(Arc::new(SampleData {
        samples,
        sample_rate: spec.sample_rate,
    }))
}

#[derive(Clone, Copy)]
pub(crate) struct Playback {
    pub rate: f64,
    pub start: f64,
    pub end: f64,
    pub loops: f64,
}

impl Default for Playback {
    fn default() -> Self {
        Self {
            rate: 1.0,
            start: 0.0,
            end: 1.0,
            loops: 0.0,
        }
    }
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Cursor {
    position: f64,
    initialized: bool,
}

impl Cursor {
    pub fn sample(
        &mut self,
        sample: &SampleData,
        playback: Playback,
        rate: f64,
        voice_rate: f64,
    ) -> Option<f64> {
        let length = sample.samples.len();
        if length < 2 || playback.start >= playback.end {
            return None;
        }
        let low = playback.start * length as f64;
        let high = playback.end * length as f64;
        let step = playback.rate * voice_rate * f64::from(sample.sample_rate) / rate;
        if !self.initialized {
            self.position = if step < 0.0 {
                (high - 1.0).max(low)
            } else {
                low
            };
            self.initialized = true;
        }
        if self.position < low || self.position >= high {
            if playback.loops > 0.0 {
                self.position = low + (self.position - low).rem_euclid(high - low);
            } else {
                return None;
            }
        }
        let index = (self.position.floor() as usize).min(length - 1);
        let fraction = self.position.fract();
        let value = f64::from(sample.samples[index]) * (1.0 - fraction)
            + f64::from(sample.samples[(index + 1).min(length - 1)]) * fraction;
        self.position += step;
        Some(value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ramp() -> SampleData {
        SampleData {
            samples: vec![0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0].into_boxed_slice(),
            sample_rate: 8000,
        }
    }

    #[test]
    fn t16_rates_reverse_resample_and_include_the_last_frame() {
        let sample = ramp();
        for (output_rate, rate, parent, expected) in [
            (
                8000.0,
                1.0,
                1.0,
                vec![0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0],
            ),
            (8000.0, -2.0, 1.0, vec![7.0, 5.0, 3.0, 1.0]),
            (
                16000.0,
                1.0,
                2.0,
                vec![0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0],
            ),
            (
                8000.0,
                -1.0,
                -1.0,
                vec![0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0],
            ),
        ] {
            let mut cursor = Cursor::default();
            let playback = Playback {
                rate: parent,
                ..Playback::default()
            };
            for expected in expected {
                assert_eq!(
                    cursor.sample(&sample, playback, output_rate, rate),
                    Some(expected)
                );
            }
            assert_eq!(cursor.sample(&sample, playback, output_rate, rate), None);
        }
    }

    #[test]
    fn t16_regions_loop_in_both_directions_and_interpolate_fractional_rates() {
        let sample = ramp();
        for (rate, expected) in [
            (1.0, [2.0, 3.0, 4.0, 5.0, 2.0, 3.0]),
            (-1.0, [5.0, 4.0, 3.0, 2.0, 5.0, 4.0]),
        ] {
            let mut cursor = Cursor::default();
            let playback = Playback {
                start: 0.25,
                end: 0.75,
                loops: 1.0,
                ..Playback::default()
            };
            for expected in expected {
                assert_eq!(
                    cursor.sample(&sample, playback, 8000.0, rate),
                    Some(expected)
                );
            }
        }
        let mut cursor = Cursor::default();
        for expected in [0.0, 0.5, 1.0, 1.5] {
            assert_eq!(
                cursor.sample(&sample, Playback::default(), 8000.0, 0.5),
                Some(expected)
            );
        }
        assert_eq!(
            cursor.sample(
                &sample,
                Playback {
                    start: 0.8,
                    end: 0.2,
                    ..Playback::default()
                },
                8000.0,
                1.0
            ),
            None
        );
    }
}
