use serde::{Deserialize, Serialize};

use crate::engine::{MAX_EFFECTS, MAX_SYNTHS};

pub const SOURCES: usize = MAX_SYNTHS + MAX_EFFECTS;
pub const MAX_BANDS: usize = 8;
pub const MAX_WINDOW: usize = 8192;
pub const DEFAULT_WINDOW: usize = 1024;

pub fn validate_window(window: usize) -> Result<(), &'static str> {
    if (64..=MAX_WINDOW).contains(&window) && window.is_power_of_two() {
        Ok(())
    } else {
        Err("Analysis windows must be powers of two from 64 to 8192 samples")
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub id: usize,
    pub effect: bool,
    pub version: u64,
}

impl Source {
    pub fn validate(self) -> Result<(), &'static str> {
        if self.id >= if self.effect { MAX_EFFECTS } else { MAX_SYNTHS }
            || !(1..=9_007_199_254_740_991).contains(&self.version)
        {
            return Err("Invalid native audio analysis source");
        }
        Ok(())
    }
    pub fn slot(self) -> usize {
        self.id + if self.effect { MAX_SYNTHS } else { 0 }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FftConfig {
    pub window: usize,
    pub edges: [f64; MAX_BANDS],
    pub count: usize,
    pub version: u64,
}

impl FftConfig {
    pub fn validate(self, sample_rate: u32) -> Result<(), &'static str> {
        validate_window(self.window)?;
        if !(1..=MAX_BANDS).contains(&self.count)
            || !(1..=9_007_199_254_740_991).contains(&self.version)
        {
            return Err("FFT requires one to eight frequency bands");
        }
        let mut previous = 0.0;
        for edge in &self.edges[..self.count] {
            if !edge.is_finite() || *edge <= previous || *edge > f64::from(sample_rate) / 2.0 {
                return Err("FFT band edges must increase and stay within half the sample rate");
            }
            previous = *edge;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Snapshot {
    pub values: [f64; SOURCES],
    pub versions: [u64; SOURCES],
    pub bands: [f64; MAX_BANDS],
    pub fft_version: u64,
}

impl Snapshot {
    pub fn value(self, source: Source) -> f64 {
        if source.validate().is_ok() && self.versions[source.slot()] == source.version {
            self.values[source.slot()]
        } else {
            0.0
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Mapping {
    pub source: Source,
    pub multiplier: f64,
    pub offset: f64,
}

impl Mapping {
    pub fn validate(self) -> Result<(), &'static str> {
        self.source.validate()?;
        validate_coefficients(self.multiplier, self.offset)
    }
    pub fn value(self, snapshot: Option<Snapshot>, bounds: (f64, f64)) -> f64 {
        let amplitude = snapshot.map_or(0.0, |snapshot| snapshot.value(self.source));
        (amplitude * self.multiplier + self.offset).clamp(bounds.0, bounds.1)
    }
}

fn validate_coefficients(multiplier: f64, offset: f64) -> Result<(), &'static str> {
    if !multiplier.is_finite()
        || !offset.is_finite()
        || multiplier.abs() > 10000.0
        || offset.abs() > 10000.0
    {
        return Err("Mapping coefficients must be finite and between -10000 and 10000");
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct BandMapping {
    pub index: usize,
    pub version: u64,
    pub multiplier: f64,
    pub offset: f64,
}
impl BandMapping {
    pub fn validate(self) -> Result<(), &'static str> {
        if self.index >= MAX_BANDS || !(1..=9_007_199_254_740_991).contains(&self.version) {
            return Err("FFT mappings require a live band configuration");
        }
        validate_coefficients(self.multiplier, self.offset)
    }
    pub fn value(self, snapshot: Option<Snapshot>, bounds: (f64, f64)) -> f64 {
        let value = snapshot
            .filter(|s| s.fft_version == self.version)
            .map_or(0.0, |s| s.bands.get(self.index).copied().unwrap_or(0.0));
        (value * self.multiplier + self.offset).clamp(bounds.0, bounds.1)
    }
}
struct Envelope {
    energies: Box<[f64]>,
    window: usize,
    index: usize,
    count: usize,
    sum: f64,
    nonzero: usize,
}

impl Envelope {
    fn new() -> Self {
        Self {
            energies: vec![0.0; MAX_WINDOW].into_boxed_slice(),
            window: DEFAULT_WINDOW,
            index: 0,
            count: 0,
            sum: 0.0,
            nonzero: 0,
        }
    }
    fn reset(&mut self, window: usize) {
        self.window = window;
        self.index = 0;
        self.count = 0;
        self.sum = 0.0;
        self.nonzero = 0;
    }
    fn push(&mut self, frame: [f64; 2]) -> f64 {
        let energy = frame
            .map(|sample| {
                let sample = if sample.is_finite() {
                    sample.clamp(-1_000_000.0, 1_000_000.0)
                } else {
                    0.0
                };
                sample * sample * 0.5
            })
            .iter()
            .sum();
        if self.count == self.window {
            self.sum -= self.energies[self.index];
            self.nonzero -= usize::from(self.energies[self.index] > 0.0);
        } else {
            self.count += 1;
        }
        self.energies[self.index] = energy;
        self.nonzero += usize::from(energy > 0.0);
        self.sum = (self.sum + energy).max(0.0);
        if self.nonzero == 0 {
            self.sum = 0.0;
        }
        self.index = (self.index + 1) % self.window;
        (self.sum / self.window as f64).sqrt().min(1.0)
    }
}

struct Spectrum {
    config: Option<FftConfig>,
    left: Box<[f64]>,
    right: Box<[f64]>,
    real: Box<[f64]>,
    imaginary: Box<[f64]>,
    hann: Box<[f64]>,
    count: usize,
    capture: usize,
    processing: usize,
    phase: Option<Phase>,
    powers: [f64; MAX_BANDS],
}

#[derive(Clone, Copy)]
enum Phase {
    Copy {
        channel: usize,
        index: usize,
    },
    Reverse {
        channel: usize,
        index: usize,
        reverse: usize,
    },
    Transform {
        channel: usize,
        stage: Stage,
    },
    Bands {
        channel: usize,
        index: usize,
    },
}

#[derive(Clone, Copy)]
struct Stage {
    length: usize,
    start: usize,
    offset: usize,
    rotation: (f64, f64),
    step: (f64, f64),
}

impl Stage {
    fn new(length: usize) -> Self {
        let (imaginary, real) = (-std::f64::consts::TAU / length as f64).sin_cos();
        Self {
            length,
            start: 0,
            offset: 0,
            rotation: (1.0, 0.0),
            step: (real, imaginary),
        }
    }
}

impl Spectrum {
    fn new() -> Self {
        Self {
            config: None,
            left: vec![0.0; MAX_WINDOW * 2].into_boxed_slice(),
            right: vec![0.0; MAX_WINDOW * 2].into_boxed_slice(),
            real: vec![0.0; MAX_WINDOW].into_boxed_slice(),
            imaginary: vec![0.0; MAX_WINDOW].into_boxed_slice(),
            hann: (0..MAX_WINDOW)
                .map(|index| {
                    0.5 - 0.5 * (std::f64::consts::TAU * index as f64 / MAX_WINDOW as f64).cos()
                })
                .collect(),
            count: 0,
            capture: 0,
            processing: 0,
            phase: None,
            powers: [0.0; MAX_BANDS],
        }
    }
    fn configure(&mut self, config: FftConfig) {
        self.config = Some(config);
        self.count = 0;
        self.capture = 0;
        self.phase = None;
    }
    fn push(&mut self, frame: [f64; 2], rate: f64) -> Option<[f64; MAX_BANDS]> {
        let config = self.config?;
        let frame = frame.map(|value| if value.is_finite() { value } else { 0.0 });
        let index = self.capture * MAX_WINDOW + self.count;
        self.left[index] = frame[0];
        self.right[index] = frame[1];
        self.count += 1;
        if self.count == config.window {
            self.count = 0;
            if self.phase.is_none() {
                self.processing = self.capture;
                self.capture ^= 1;
                self.powers.fill(0.0);
                self.phase = Some(Phase::Copy {
                    channel: 0,
                    index: 0,
                });
            }
        }
        // Double buffers protect captured audio while fixed work keeps callback costs steady.
        for _ in 0..128 {
            match self.phase? {
                Phase::Copy { channel, index } => {
                    let input = if channel == 0 {
                        &self.left
                    } else {
                        &self.right
                    };
                    self.real[index] = input[self.processing * MAX_WINDOW + index]
                        * self.hann[index * MAX_WINDOW / config.window];
                    self.imaginary[index] = 0.0;
                    self.phase = Some(if index + 1 == config.window {
                        Phase::Reverse {
                            channel,
                            index: 1,
                            reverse: 0,
                        }
                    } else {
                        Phase::Copy {
                            channel,
                            index: index + 1,
                        }
                    });
                }
                Phase::Reverse {
                    channel,
                    index,
                    mut reverse,
                } => {
                    let mut bit = config.window >> 1;
                    while reverse & bit != 0 {
                        reverse ^= bit;
                        bit >>= 1;
                    }
                    reverse ^= bit;
                    if index < reverse {
                        self.real.swap(index, reverse);
                        self.imaginary.swap(index, reverse);
                    }
                    self.phase = Some(if index + 1 == config.window {
                        Phase::Transform {
                            channel,
                            stage: Stage::new(2),
                        }
                    } else {
                        Phase::Reverse {
                            channel,
                            index: index + 1,
                            reverse,
                        }
                    });
                }
                Phase::Transform { channel, mut stage } => {
                    let even = stage.start + stage.offset;
                    let odd = even + stage.length / 2;
                    let (rotation_real, rotation_imaginary) = stage.rotation;
                    let right_real =
                        self.real[odd] * rotation_real - self.imaginary[odd] * rotation_imaginary;
                    let right_imaginary =
                        self.real[odd] * rotation_imaginary + self.imaginary[odd] * rotation_real;
                    self.real[odd] = self.real[even] - right_real;
                    self.imaginary[odd] = self.imaginary[even] - right_imaginary;
                    self.real[even] += right_real;
                    self.imaginary[even] += right_imaginary;
                    stage.rotation = (
                        rotation_real * stage.step.0 - rotation_imaginary * stage.step.1,
                        rotation_real * stage.step.1 + rotation_imaginary * stage.step.0,
                    );
                    stage.offset += 1;
                    if stage.offset == stage.length / 2 {
                        stage.offset = 0;
                        stage.rotation = (1.0, 0.0);
                        stage.start += stage.length;
                        if stage.start == config.window {
                            stage = Stage::new(stage.length * 2);
                        }
                    }
                    self.phase = Some(if stage.length > config.window {
                        Phase::Bands { channel, index: 1 }
                    } else {
                        Phase::Transform { channel, stage }
                    });
                }
                Phase::Bands { channel, index } => {
                    let frequency = index as f64 * rate / config.window as f64;
                    if let Some(band) = config.edges[..config.count].iter().position(|edge| {
                        frequency < *edge || frequency == rate / 2.0 && frequency == *edge
                    }) {
                        let power = self.real[index] * self.real[index]
                            + self.imaginary[index] * self.imaginary[index];
                        self.powers[band] += power
                            * if index == config.window / 2 {
                                0.25
                            } else {
                                0.5
                            };
                    }
                    if index == config.window / 2 {
                        if channel == 0 {
                            self.phase = Some(Phase::Copy {
                                channel: 1,
                                index: 0,
                            });
                        } else {
                            self.phase = None;
                            return Some(self.powers.map(|power| {
                                (power * 16.0 / (3.0 * (config.window * config.window) as f64))
                                    .sqrt()
                                    .clamp(0.0, 1.0)
                            }));
                        }
                    } else {
                        self.phase = Some(Phase::Bands {
                            channel,
                            index: index + 1,
                        });
                    }
                }
            }
        }
        None
    }
}

pub struct Bank {
    envelopes: Box<[Envelope]>,
    spectrum: Spectrum,
    snapshot: Snapshot,
}

impl Default for Bank {
    fn default() -> Self {
        Self {
            envelopes: (0..SOURCES).map(|_| Envelope::new()).collect(),
            spectrum: Spectrum::new(),
            snapshot: Snapshot::default(),
        }
    }
}

impl Bank {
    pub fn configure(&mut self, source: Source, window: usize) -> Result<(), &'static str> {
        source.validate()?;
        validate_window(window)?;
        self.envelopes[source.slot()].reset(window);
        self.snapshot.values[source.slot()] = 0.0;
        self.snapshot.versions[source.slot()] = source.version;
        Ok(())
    }
    pub fn configure_fft(&mut self, config: FftConfig, rate: u32) -> Result<(), &'static str> {
        config.validate(rate)?;
        self.spectrum.configure(config);
        self.snapshot.bands.fill(0.0);
        self.snapshot.fft_version = config.version;
        Ok(())
    }
    pub fn stop_fft(&mut self) {
        self.spectrum.config = None;
        self.snapshot.bands.fill(0.0);
        self.snapshot.fft_version = 0;
    }
    pub fn clear_source(&mut self, id: usize, effect: bool) {
        let slot = id + if effect { MAX_SYNTHS } else { 0 };
        self.snapshot.values[slot] = 0.0;
        self.snapshot.versions[slot] = 0;
    }
    pub fn reset(&mut self) {
        self.snapshot = Snapshot::default();
        self.stop_fft();
    }
    pub fn tap(&mut self, id: usize, effect: bool, frame: [f64; 2]) {
        let slot = id + if effect { MAX_SYNTHS } else { 0 };
        if self.snapshot.versions[slot] != 0 {
            self.snapshot.values[slot] = self.envelopes[slot].push(frame);
        }
    }
    pub fn master(&mut self, frame: [f32; 2], rate: f64) {
        if let Some(bands) = self.spectrum.push(frame.map(f64::from), rate) {
            self.snapshot.bands = bands;
        }
    }
    pub fn snapshot(&self) -> Snapshot {
        self.snapshot
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn envelope_windows_reset_and_stereo_energy_survives_phase_cancellation() {
        let source = Source {
            id: 0,
            effect: false,
            version: 1,
        };
        let mut bank = Bank::default();
        bank.configure(source, 64).unwrap();
        bank.tap(0, false, [0.5, -0.5]);
        assert_eq!(bank.snapshot().value(source), 0.5 / 8.0);
        for _ in 1..64 {
            bank.tap(0, false, [0.5, -0.5]);
        }
        assert_eq!(bank.snapshot().value(source), 0.5);
        for _ in 0..64 {
            bank.tap(0, false, [0.0; 2]);
        }
        assert_eq!(bank.snapshot().value(source), 0.0);
        bank.configure(
            Source {
                version: 2,
                ..source
            },
            128,
        )
        .unwrap();
        assert_eq!(bank.snapshot().value(source), 0.0);
        bank.tap(0, false, [1.0; 2]);
        assert!((bank.snapshot().values[0] - 1.0 / 128.0_f64.sqrt()).abs() < 1e-12);
        bank.reset();
        assert_eq!(bank.snapshot(), Snapshot::default());
    }

    #[test]
    fn fft_distinguishes_bands_with_bounded_latency_and_stereo_power() {
        let mut bank = Bank::default();
        let config = FftConfig {
            window: 1024,
            edges: [150.0, 1400.0, 4096.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            count: 3,
            version: 1,
        };
        for (band, frequency) in [(0, 64.0), (1, 512.0), (2, 2048.0)] {
            bank.configure_fft(config, 8192).unwrap();
            for index in 0..1280 {
                let value =
                    (std::f64::consts::TAU * frequency * index as f64 / 8192.0).sin() as f32 * 0.5;
                bank.master([value, -value], 8192.0);
                if index < 1024 {
                    assert_eq!(bank.snapshot().bands, [0.0; MAX_BANDS]);
                }
            }
            let values = bank.snapshot().bands;
            assert!((values[band] - 0.5 / 2.0_f64.sqrt()).abs() < 1e-6);
            for (index, value) in values.iter().enumerate() {
                if index != band {
                    assert!(*value < 1e-6);
                }
            }
        }
        bank.stop_fft();
        assert_eq!(bank.snapshot().bands, [0.0; MAX_BANDS]);
    }

    #[test]
    fn rejects_unbounded_settings_without_replacing_live_analysis() {
        let mut bank = Bank::default();
        let source = Source {
            id: 0,
            effect: false,
            version: 1,
        };
        bank.configure(source, 64).unwrap();
        bank.tap(0, false, [1.0; 2]);
        let before = bank.snapshot();
        for window in [0, 63, 65, 16384] {
            assert!(bank.configure(source, window).is_err());
            assert_eq!(bank.snapshot(), before);
        }
        let config = FftConfig {
            window: 64,
            edges: [200.0, 100.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
            count: 2,
            version: 1,
        };
        assert!(bank.configure_fft(config, 8000).is_err());
        assert!(
            bank.configure_fft(
                FftConfig {
                    edges: [5000.0; MAX_BANDS],
                    count: 1,
                    ..config
                },
                8000
            )
            .is_err()
        );
        let mapping = Mapping {
            source,
            multiplier: 4.0,
            offset: 1.0,
        };
        assert_eq!(mapping.value(Some(before), (0.05, 4.0)), 1.5);
        assert_eq!(mapping.value(None, (0.05, 4.0)), 1.0);
    }
}
