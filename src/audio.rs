use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
    mpsc::{Receiver, sync_channel},
};

use cpal::{
    FromSample, SizedSample,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use rtrb::{Consumer, Producer, RingBuffer};

use crate::{
    engine::{AudioCommand, CommandBatch, Engine, SampleData},
    worker::ClockSnapshot,
};

const CALLBACK_GENERATION_MASK: u64 = u64::MAX >> 8;
fn callback_error(error: &AtomicU64, generation: u64) -> Option<&'static str> {
    let value = error.swap(0, Ordering::AcqRel);
    (value != 0 && value >> 8 == generation & CALLBACK_GENERATION_MASK)
        .then(|| crate::callbacks::error_message(value as u8))
}

struct Shared {
    callback_error: AtomicU64,
    callbacks: [AtomicU64; 10],
    master_revision: [AtomicU64; 2],
    generation: AtomicU64,
    acknowledged: AtomicU64,
    clock_generation: AtomicU64,
    position: AtomicU64,
    seconds: AtomicU64,
    bpm: AtomicU64,
    volume: AtomicU64,
    running: AtomicBool,
    dc_blocker: AtomicBool,
    command_error: AtomicBool,
    sample_rate: u32,
    signal_values: [AtomicU64; crate::signals::MAX_SIGNALS],
    signal_versions: [AtomicU64; crate::signals::MAX_SIGNALS],
    signal_epoch: AtomicU64,
    analysis_values: [AtomicU64; crate::analysis::SOURCES],
    analysis_versions: [AtomicU64; crate::analysis::SOURCES],
    analysis_bands: [AtomicU64; crate::analysis::MAX_BANDS],
    fft_version: AtomicU64,
    inspections: [[AtomicU64; crate::inspection::VALUES + 3]; crate::inspection::CAPACITY],
}

impl Default for Shared {
    fn default() -> Self {
        Self {
            callback_error: AtomicU64::new(0),
            callbacks: std::array::from_fn(|_| AtomicU64::new(0)),
            master_revision: std::array::from_fn(|_| AtomicU64::new(0)),
            generation: AtomicU64::new(0),
            acknowledged: AtomicU64::new(0),
            clock_generation: AtomicU64::new(0),
            position: AtomicU64::new(0.0_f64.to_bits()),
            seconds: AtomicU64::new(0.0_f64.to_bits()),
            bpm: AtomicU64::new(120.0_f64.to_bits()),
            volume: AtomicU64::new(0.8_f64.to_bits()),
            running: AtomicBool::new(true),
            dc_blocker: AtomicBool::new(false),
            command_error: AtomicBool::new(false),
            sample_rate: 48_000,
            signal_values: std::array::from_fn(|_| AtomicU64::new(0)),
            signal_versions: std::array::from_fn(|_| AtomicU64::new(0)),
            signal_epoch: AtomicU64::new(0),
            analysis_values: std::array::from_fn(|_| AtomicU64::new(0)),
            analysis_versions: std::array::from_fn(|_| AtomicU64::new(0)),
            analysis_bands: std::array::from_fn(|_| AtomicU64::new(0)),
            fft_version: AtomicU64::new(0),
            inspections: std::array::from_fn(|_| std::array::from_fn(|_| AtomicU64::new(0))),
        }
    }
}

impl Shared {
    fn publish_signals(&self, snapshot: crate::signals::SignalSnapshot) {
        self.signal_epoch.fetch_add(1, Ordering::AcqRel);
        for id in 0..crate::signals::MAX_SIGNALS {
            self.signal_values[id].store(
                snapshot.values[id].unwrap_or(0.0).to_bits(),
                Ordering::Relaxed,
            );
            self.signal_versions[id].store(snapshot.versions[id], Ordering::Relaxed);
        }
        self.signal_epoch.fetch_add(1, Ordering::Release);
    }
    fn signal_snapshot(&self) -> Option<crate::signals::SignalSnapshot> {
        self.read_snapshot(|| {
            let versions =
                std::array::from_fn(|id| self.signal_versions[id].load(Ordering::Acquire));
            let values = std::array::from_fn(|id| {
                (versions[id] != 0)
                    .then(|| f64::from_bits(self.signal_values[id].load(Ordering::Acquire)))
            });
            crate::signals::SignalSnapshot { values, versions }
        })
    }
    fn read_snapshot<T>(&self, read: impl FnOnce() -> T) -> Option<T> {
        let generation = self.generation.load(Ordering::Acquire);
        if self.clock_generation.load(Ordering::Acquire) != generation {
            return None;
        }
        let epoch = self.signal_epoch.load(Ordering::Acquire);
        if !epoch.is_multiple_of(2) {
            return None;
        }
        let snapshot = read();
        (epoch == self.signal_epoch.load(Ordering::Acquire)
            && generation == self.generation.load(Ordering::Acquire))
        .then_some(snapshot)
    }
    fn publish_analysis(&self, snapshot: crate::analysis::Snapshot) {
        self.signal_epoch.fetch_add(1, Ordering::AcqRel);
        for id in 0..crate::analysis::SOURCES {
            self.analysis_values[id].store(snapshot.values[id].to_bits(), Ordering::Relaxed);
            self.analysis_versions[id].store(snapshot.versions[id], Ordering::Relaxed);
        }
        for id in 0..crate::analysis::MAX_BANDS {
            self.analysis_bands[id].store(snapshot.bands[id].to_bits(), Ordering::Relaxed);
        }
        self.fft_version
            .store(snapshot.fft_version, Ordering::Relaxed);
        self.signal_epoch.fetch_add(1, Ordering::Release);
    }
    fn analysis_snapshot(&self) -> Option<crate::analysis::Snapshot> {
        self.read_snapshot(|| crate::analysis::Snapshot {
            values: std::array::from_fn(|id| {
                f64::from_bits(self.analysis_values[id].load(Ordering::Acquire))
            }),
            versions: std::array::from_fn(|id| self.analysis_versions[id].load(Ordering::Acquire)),
            bands: std::array::from_fn(|id| {
                f64::from_bits(self.analysis_bands[id].load(Ordering::Acquire))
            }),
            fft_version: self.fft_version.load(Ordering::Acquire),
        })
    }
    fn publish_inspections(&self, snapshot: crate::inspection::Snapshot) {
        self.signal_epoch.fetch_add(1, Ordering::AcqRel);
        for (target, sample) in self.inspections.iter().zip(snapshot.samples) {
            target[0].store(sample.request, Ordering::Relaxed);
            target[1].store(sample.mask, Ordering::Relaxed);
            target[2].store(sample.seconds.to_bits(), Ordering::Relaxed);
            for (target, value) in target[3..].iter().zip(sample.values) {
                target.store(value.to_bits(), Ordering::Relaxed);
            }
        }
        self.signal_epoch.fetch_add(1, Ordering::Release);
    }
    fn inspection_snapshot(&self) -> Option<crate::inspection::Snapshot> {
        self.read_snapshot(|| crate::inspection::Snapshot {
            samples: std::array::from_fn(|index| {
                let source = &self.inspections[index];
                crate::inspection::Sample {
                    request: source[0].load(Ordering::Acquire),
                    mask: source[1].load(Ordering::Acquire),
                    seconds: f64::from_bits(source[2].load(Ordering::Acquire)),
                    values: std::array::from_fn(|index| {
                        f64::from_bits(source[index + 3].load(Ordering::Acquire))
                    }),
                }
            }),
        })
    }
    fn clock(&self) -> ClockSnapshot {
        let mut clock = ClockSnapshot {
            volume: f64::from_bits(self.volume.load(Ordering::Acquire)),
            running: self.running.load(Ordering::Acquire),
            sample_rate: self.sample_rate,
            ..Default::default()
        };
        // A callback finishing after Reset may still publish the previous clock.
        if self.clock_generation.load(Ordering::Acquire) == self.generation.load(Ordering::Acquire)
        {
            clock.seconds = f64::from_bits(self.seconds.load(Ordering::Acquire));
            clock.position = f64::from_bits(self.position.load(Ordering::Acquire));
            clock.bpm = f64::from_bits(self.bpm.load(Ordering::Acquire));
            clock.analysis = self.analysis_snapshot();
        }
        clock
    }
}

enum Asset {
    Sample(Arc<SampleData>),
    Soundfont(Arc<crate::soundfont::Instrument>),
}
impl Asset {
    fn same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Sample(a), Self::Sample(b)) => Arc::ptr_eq(a, b),
            (Self::Soundfont(a), Self::Soundfont(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
}

pub struct AudioOutput {
    _stream: cpal::Stream,
    producer: Producer<Arc<CommandBatch>>,
    shared: Arc<Shared>,
    errors: Receiver<cpal::StreamError>,
    assets: Vec<Asset>,
    retired: Vec<(u64, Vec<Asset>)>,
    in_flight: Vec<Arc<CommandBatch>>,
    pub description: String,
}

impl AudioOutput {
    pub fn open() -> Result<Self, String> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or("No default audio output device is available")?;
        let supported = device
            .default_output_config()
            .map_err(|error| format!("Cannot read audio configuration: {error}"))?;
        let name = device
            .name()
            .map_err(|error| format!("Cannot read audio device name: {error}"))?;
        let description = format!(
            "{name} / {} Hz / {} channels",
            supported.sample_rate().0,
            supported.channels()
        );
        let format = supported.sample_format();
        let config = supported.config();
        let (producer, consumer) = RingBuffer::new(4);
        let (error_sender, errors) = sync_channel(8);
        let shared = Arc::new(Shared {
            sample_rate: config.sample_rate.0,
            ..Default::default()
        });
        let on_error = move |error| {
            eprintln!("Audio stream error: {error}");
            if let Err(error) = error_sender.try_send(error) {
                eprintln!("Cannot deliver audio error to the editor: {error}");
            }
        };
        let stream = match format {
            cpal::SampleFormat::F32 => {
                build::<f32>(&device, &config, consumer, shared.clone(), on_error)
            }
            cpal::SampleFormat::F64 => {
                build::<f64>(&device, &config, consumer, shared.clone(), on_error)
            }
            cpal::SampleFormat::I16 => {
                build::<i16>(&device, &config, consumer, shared.clone(), on_error)
            }
            cpal::SampleFormat::I32 => {
                build::<i32>(&device, &config, consumer, shared.clone(), on_error)
            }
            cpal::SampleFormat::U16 => {
                build::<u16>(&device, &config, consumer, shared.clone(), on_error)
            }
            cpal::SampleFormat::U32 => {
                build::<u32>(&device, &config, consumer, shared.clone(), on_error)
            }
            other => Err(format!("Unsupported audio sample format: {other}")),
        }?;
        stream
            .play()
            .map_err(|error| format!("Cannot start audio playback: {error}"))?;
        Ok(Self {
            _stream: stream,
            producer,
            shared,
            errors,
            assets: Vec::new(),
            retired: Vec::new(),
            in_flight: Vec::new(),
            description,
        })
    }
    pub fn send(&mut self, commands: &[AudioCommand]) -> Result<(), String> {
        self.send_at(commands, None)
    }
    pub fn send_at(
        &mut self,
        commands: &[AudioCommand],
        start_at: Option<f64>,
    ) -> Result<(), String> {
        if start_at.is_some_and(|position| !position.is_finite() || position < 0.0) {
            return Err("Audio execution position must be finite and nonnegative".into());
        }
        self.maintain();
        if start_at.is_some()
            && self.in_flight.iter().any(|batch| {
                batch.start_at.is_some()
                    && batch.generation == self.shared.generation.load(Ordering::Acquire)
            })
        {
            return Err("Only one whole evaluation may await its bar".into());
        }
        if commands.is_empty() {
            return Ok(());
        }
        let incoming = commands.iter().filter_map(|command| {
            if let AudioCommand::Sample { data, .. }
            | AudioCommand::SampleSlot { data, .. }
            | AudioCommand::RemoteSampleSlot { data, .. } = command
            {
                Some(Asset::Sample(data.clone()))
            } else if let AudioCommand::Soundfont {
                data: Some(data), ..
            } = command
            {
                Some(Asset::Soundfont(data.clone()))
            } else {
                None
            }
        });
        for data in incoming {
            if !self.assets.iter().any(|asset| asset.same(&data)) {
                if self.assets.len() == 64 {
                    return Err("At most 64 native sample or preset assets per session; Reset reclaims them".into());
                }
                if let Asset::Soundfont(font) = &data {
                    let retained = self
                        .assets
                        .iter()
                        .chain(self.retired.iter().flat_map(|(_, assets)| assets))
                        .filter_map(|asset| match asset {
                            Asset::Soundfont(data) => Some(data.as_ref()),
                            Asset::Sample(_) => None,
                        });
                    let bytes = crate::soundfont::Instrument::retained_bytes(
                        std::iter::once(font.as_ref()).chain(retained),
                    );
                    if bytes > 256 * 1024 * 1024 {
                        return Err("Native sound banks may retain at most 256 MiB per session; Reset reclaims them".into());
                    }
                }
                self.assets.push(data);
            }
        }
        let mut batch = CommandBatch::new(commands)?;
        batch.generation = self.shared.generation.load(Ordering::Acquire);
        batch.start_at = start_at;
        batch.master_revision =
            std::array::from_fn(|index| self.shared.master_revision[index].load(Ordering::Acquire));
        let batch = Arc::new(batch);
        if self.producer.is_full() {
            return Err("Audio queue is full; script not committed".into());
        }
        let volume = f64::from_bits(self.shared.volume.load(Ordering::Acquire));
        let running = self.shared.running.load(Ordering::Acquire);
        if start_at.is_none()
            && let Some(volume) = commands.iter().rev().find_map(|command| {
                if let AudioCommand::Volume(volume) = command {
                    Some(*volume)
                } else {
                    None
                }
            })
        {
            self.set_volume(volume);
        }
        if start_at.is_none()
            && let Some(running) = commands.iter().rev().find_map(|command| {
                if let AudioCommand::Transport(running) = command {
                    Some(*running)
                } else {
                    None
                }
            })
        {
            self.set_running(running);
        }
        if self.producer.push(batch.clone()).is_err() {
            self.set_volume(volume);
            self.set_running(running);
            return Err("Audio queue is full; script not committed".into());
        }
        self.in_flight.push(batch);
        Ok(())
    }
    pub fn reset(&mut self) {
        self.shared.callback_error.store(0, Ordering::Release);
        let previous = self.shared.generation.fetch_add(1, Ordering::AcqRel);
        if !self.assets.is_empty() {
            self.retired
                .push((previous, std::mem::take(&mut self.assets)));
        }
        self.shared.running.store(true, Ordering::Release);
        self.shared
            .position
            .store(0.0_f64.to_bits(), Ordering::Release);
        self.shared
            .seconds
            .store(0.0_f64.to_bits(), Ordering::Release);
        self.shared
            .bpm
            .store(120.0_f64.to_bits(), Ordering::Release);
    }
    pub fn maintain(&mut self) {
        // Keep batch destruction off the audio thread, including rejected generations.
        self.in_flight.retain(|batch| Arc::strong_count(batch) > 1);
        let generation = self.shared.acknowledged.load(Ordering::Acquire);
        self.retired.retain(|(retired, _)| *retired >= generation);
    }
    pub fn set_running(&self, running: bool) {
        self.shared.master_revision[1].fetch_add(1, Ordering::AcqRel);
        self.shared.running.store(running, Ordering::Release);
    }
    pub fn set_volume(&self, volume: f64) {
        self.shared.master_revision[0].fetch_add(1, Ordering::AcqRel);
        self.shared
            .volume
            .store(volume.to_bits(), Ordering::Release);
    }
    pub fn set_dc_blocker(&self, enabled: bool) {
        self.shared.dc_blocker.store(enabled, Ordering::Release);
    }
    pub fn clock(&self) -> ClockSnapshot {
        self.shared.clock()
    }
    pub fn signal_snapshot(&self) -> Option<crate::signals::SignalSnapshot> {
        self.shared.signal_snapshot()
    }
    pub fn inspection_snapshot(&self) -> Option<crate::inspection::Snapshot> {
        self.shared.inspection_snapshot()
    }
    pub fn callback_error(&self) -> Option<&'static str> {
        callback_error(
            &self.shared.callback_error,
            self.shared.generation.load(Ordering::Acquire),
        )
    }
    pub fn callback_snapshot(&self) -> Option<crate::callbacks::Snapshot> {
        let generation = self.shared.generation.load(Ordering::Acquire);
        if self.shared.clock_generation.load(Ordering::Acquire) != generation {
            return None;
        }
        let data = &self.shared.callbacks;
        let version = data[0].load(Ordering::Acquire);
        if version & 1 != 0 {
            return None;
        }
        let values: [u64; 9] = std::array::from_fn(|index| data[index + 1].load(Ordering::Acquire));
        if data[0].load(Ordering::Acquire) != version
            || self.shared.generation.load(Ordering::Acquire) != generation
        {
            return None;
        }
        Some(crate::callbacks::Snapshot {
            calls: values[0],
            logs: values[1],
            log_len: values[2] as u8,
            log: [values[3], values[4], values[5]].map(f64::from_bits),
            filter: [values[6], values[7], values[8]].map(f64::from_bits),
            error: 0,
        })
    }
    pub fn errors(&self) -> impl Iterator<Item = String> + '_ {
        self.errors.try_iter().map(|error| error.to_string()).chain(
            self.shared
                .command_error
                .swap(false, Ordering::AcqRel)
                .then(|| {
                    "Rejected native audio routing, signal, or live pattern controls".to_owned()
                }),
        )
    }
}

#[cfg(test)]
fn consume(
    consumer: &mut Consumer<Arc<CommandBatch>>,
    engine: &mut Engine,
    shared: &Shared,
    generation: &mut u64,
) {
    consume_scheduled(
        consumer,
        engine,
        shared,
        generation,
        &mut Pending::default(),
    );
}

#[derive(Default)]
struct Pending {
    batch: Option<Arc<CommandBatch>>,
}

fn apply_batch(batch: &CommandBatch, engine: &mut Engine, shared: &Shared) -> bool {
    for command in batch.commands() {
        if engine.apply_ref(command).is_err() {
            shared.command_error.store(true, Ordering::Release);
            shared.generation.fetch_add(1, Ordering::AcqRel);
            engine.reset();
            return false;
        }
    }
    if batch.start_at.is_some() {
        if batch.master_revision[0] == shared.master_revision[0].load(Ordering::Acquire) {
            shared
                .volume
                .store(engine.volume.to_bits(), Ordering::Release);
        }
        if batch.master_revision[1] == shared.master_revision[1].load(Ordering::Acquire) {
            shared.running.store(engine.running, Ordering::Release);
        }
    }
    true
}

impl Pending {
    fn tick(&mut self, engine: &mut Engine, shared: &Shared, generation: &mut u64) {
        let expected = shared.generation.load(Ordering::Acquire);
        if expected != *generation {
            self.batch = None;
            engine.reset();
            *generation = expected;
            shared.acknowledged.store(expected, Ordering::Release);
        }
        if self.batch.as_ref().is_some_and(|batch| {
            batch
                .start_at
                .is_none_or(|position| engine.position() + 1e-9 >= position)
        }) && let Some(batch) = self.batch.take()
        {
            apply_batch(&batch, engine, shared);
            engine.running = shared.running.load(Ordering::Acquire);
            engine.volume = f64::from_bits(shared.volume.load(Ordering::Acquire));
        }
    }
}

fn consume_scheduled(
    consumer: &mut Consumer<Arc<CommandBatch>>,
    engine: &mut Engine,
    shared: &Shared,
    generation: &mut u64,
    pending: &mut Pending,
) {
    let expected = shared.generation.load(Ordering::Acquire);
    if *generation != expected {
        pending.batch = None;
        engine.reset();
        *generation = expected;
    }
    for _ in 0..4 {
        let Ok(batch) = consumer.pop() else {
            break;
        };
        if batch.generation != expected {
            continue;
        }
        if batch
            .start_at
            .is_some_and(|position| position > engine.position() + 1e-9)
        {
            if pending.batch.is_some() {
                shared.command_error.store(true, Ordering::Release);
                shared.generation.fetch_add(1, Ordering::AcqRel);
                engine.reset();
                return;
            }
            pending.batch = Some(batch);
        } else if !apply_batch(&batch, engine, shared) {
            return;
        }
    }
    shared.acknowledged.store(expected, Ordering::Release);
    // The UI owns master controls; queued commands must not undo newer actions.
    engine.running = shared.running.load(Ordering::Acquire);
    engine.volume = f64::from_bits(shared.volume.load(Ordering::Acquire));
}

struct DcBlocker {
    coefficient: f64,
    input: [f64; 2],
    output: [f64; 2],
    enabled: bool,
    generation: u64,
}

impl DcBlocker {
    fn new(sample_rate: u32) -> Self {
        Self {
            coefficient: (-std::f64::consts::TAU * 5.0 / f64::from(sample_rate)).exp(),
            input: [0.0; 2],
            output: [0.0; 2],
            enabled: false,
            generation: 0,
        }
    }

    fn configure(&mut self, enabled: bool, generation: u64) {
        if self.enabled != enabled || self.generation != generation {
            self.input = [0.0; 2];
            self.output = [0.0; 2];
        }
        self.enabled = enabled;
        self.generation = generation;
    }

    fn process(&mut self, frame: [f32; 2]) -> [f32; 2] {
        if !self.enabled {
            return frame;
        }
        std::array::from_fn(|channel| {
            let input = f64::from(frame[channel]);
            let output = input - self.input[channel] + self.coefficient * self.output[channel];
            self.input[channel] = input;
            self.output[channel] = output;
            output.clamp(-1.0, 1.0) as f32
        })
    }
}

fn build<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    mut consumer: Consumer<Arc<CommandBatch>>,
    shared: Arc<Shared>,
    on_error: impl FnMut(cpal::StreamError) + Send + 'static,
) -> Result<cpal::Stream, String>
where
    T: SizedSample + FromSample<f32>,
{
    let mut engine = Box::new(Engine::new(config.sample_rate.0)?);
    let channels = usize::from(config.channels);
    if channels == 0 {
        return Err("Audio device reports zero output channels".into());
    }
    let mut generation = 0;
    let mut pending = Pending::default();
    let mut dc_blocker = DcBlocker::new(config.sample_rate.0);
    device
        .build_output_stream(
            config,
            move |output: &mut [T], _: &cpal::OutputCallbackInfo| {
                consume_scheduled(
                    &mut consumer,
                    &mut engine,
                    &shared,
                    &mut generation,
                    &mut pending,
                );
                dc_blocker.configure(
                    shared.dc_blocker.load(Ordering::Acquire) && engine.running,
                    shared.generation.load(Ordering::Acquire),
                );
                for frame in output.chunks_mut(channels) {
                    pending.tick(&mut engine, &shared, &mut generation);
                    let [left, right] = dc_blocker.process(engine.next_frame());
                    if channels == 1 {
                        frame[0] = T::from_sample((left + right) * 0.5);
                    } else {
                        frame.fill(T::from_sample(0.0));
                        frame[0] = T::from_sample(left);
                        frame[1] = T::from_sample(right);
                    }
                    if engine.take_signal_error() {
                        shared.command_error.store(true, Ordering::Release);
                        shared.generation.fetch_add(1, Ordering::AcqRel);
                        engine.reset();
                    }
                    shared.publish_signals(engine.signal_snapshot());
                }
                shared
                    .position
                    .store(engine.position().to_bits(), Ordering::Release);
                shared
                    .seconds
                    .store(engine.seconds().to_bits(), Ordering::Release);
                shared.bpm.store(engine.bpm().to_bits(), Ordering::Release);
                shared.publish_analysis(engine.analysis_snapshot());
                shared.publish_inspections(engine.inspection_snapshot());
                let callbacks = engine.callback_snapshot();
                let data = &shared.callbacks;
                data[0].fetch_add(1, Ordering::AcqRel);
                let values = [
                    callbacks.calls,
                    callbacks.logs,
                    u64::from(callbacks.log_len),
                    callbacks.log[0].to_bits(),
                    callbacks.log[1].to_bits(),
                    callbacks.log[2].to_bits(),
                    callbacks.filter[0].to_bits(),
                    callbacks.filter[1].to_bits(),
                    callbacks.filter[2].to_bits(),
                ];
                for (destination, value) in data[1..].iter().zip(values) {
                    destination.store(value, Ordering::Release);
                }
                data[0].fetch_add(1, Ordering::Release);
                let error = engine.take_callback_error();
                if error != 0 && shared.generation.load(Ordering::Acquire) == generation {
                    shared.callback_error.store(
                        ((generation & CALLBACK_GENERATION_MASK) << 8) | u64::from(error),
                        Ordering::Release,
                    );
                }
                shared.clock_generation.store(generation, Ordering::Release);
            },
            on_error,
            None,
        )
        .map_err(|error| format!("Cannot build audio output stream: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scripting::Runtime;
    #[test]
    fn callback_errors_are_nonfatal_coalesced_and_generation_checked() {
        let error = AtomicU64::new((3 << 8) | 1);
        assert_eq!(
            callback_error(&error, 3),
            Some(crate::callbacks::error_message(1))
        );
        assert_eq!(callback_error(&error, 3), None);
        error.store((3 << 8) | 5, Ordering::Release);
        assert_eq!(callback_error(&error, 4), None);
        error.store((4 << 8) | 6, Ordering::Release);
        assert_eq!(
            callback_error(&error, 4),
            Some(crate::callbacks::error_message(6))
        );
    }
    #[test]
    fn custom_graphs_and_named_sequences_fit_the_small_audio_stack_at_capacity() {
        let mut runtime = Runtime::new().unwrap();
        let source = "var Tone=Make({name:'Level',type:'Ugen',properties:{level:13.75},\
            constructor:function(){const g=Gibberish.genish;const a=g.in('level');\
            const b=g.add(a,a);const c=g.add(b,b);const d=g.add(c,c);return g.cycle(g.add(d,d));}});\
            for(let i=0;i<16;i++){var s=Tone().connect();s.level.seq([6.875,13.75],1/4);}";
        let program = runtime.evaluate(source).unwrap();
        assert_eq!(program.audio.len(), crate::engine::MAX_COMMANDS);
        let batch = Arc::new(CommandBatch::new(&program.audio).unwrap());
        let owner = batch.clone();
        let mut engine = Box::new(Engine::new(8000).unwrap());
        std::thread::Builder::new()
            .name("audio-custom-capacity".into())
            .stack_size(128 * 1024)
            .spawn(move || {
                for command in batch.commands().iter() {
                    engine.apply_ref(command).unwrap();
                }
                let mut audible = false;
                for _ in 0..5000 {
                    let frame = engine.next_frame();
                    assert!(
                        frame
                            .iter()
                            .all(|value| value.is_finite() && value.abs() <= 1.0)
                    );
                    audible |= frame[0].abs() > 0.01;
                }
                assert!(audible);
                engine.reset();
                assert_eq!(engine.next_frame(), [0.0; 2]);
            })
            .unwrap()
            .join()
            .unwrap();
        assert_eq!(Arc::strong_count(&owner), 1);
    }

    #[test]
    fn scheduled_whole_batches_apply_at_the_native_sample_boundary_and_cancel_on_reset() {
        let mut runtime = Runtime::new().unwrap();
        let program = runtime
            .evaluate("s=Sine();Clock.bpm=240;Out.gain=.2;s.inspect();")
            .unwrap();
        let mut batch = CommandBatch::new(&program.audio).unwrap();
        batch.start_at = Some(1.0);
        let batch = Arc::new(batch);
        let owner = batch.clone();
        let (mut producer, mut consumer) = RingBuffer::new(4);
        assert!(producer.push(batch).is_ok());
        let shared = Shared::default();
        let mut engine = Box::new(Engine::new(8000).unwrap());
        std::thread::Builder::new()
            .stack_size(128 * 1024)
            .spawn(move || {
                let mut generation = 0;
                let mut pending = Pending::default();
                consume_scheduled(
                    &mut consumer,
                    &mut engine,
                    &shared,
                    &mut generation,
                    &mut pending,
                );
                for _ in 0..16000 {
                    pending.tick(&mut engine, &shared, &mut generation);
                    assert_eq!(engine.bpm(), 120.0);
                    assert_eq!(engine.next_frame(), [0.0; 2]);
                }
                pending.tick(&mut engine, &shared, &mut generation);
                assert_eq!(engine.bpm(), 240.0);
                assert_eq!(engine.volume, 0.2);
                engine.next_frame();
                assert_eq!(engine.inspection_snapshot().samples[0].request, 1);
                assert_eq!(Arc::strong_count(&owner), 1);
                let mut next = CommandBatch::new(&[AudioCommand::Tempo(300.0)]).unwrap();
                next.start_at = Some(2.0);
                let next = Arc::new(next);
                let owner = next.clone();
                pending.batch = Some(next);
                shared.generation.store(1, Ordering::Release);
                pending.tick(&mut engine, &shared, &mut generation);
                assert!(pending.batch.is_none());
                assert_eq!(engine.bpm(), 120.0);
                assert_eq!(Arc::strong_count(&owner), 1);
            })
            .unwrap()
            .join()
            .unwrap();
    }

    #[test]
    fn scheduled_master_controls_preserve_newer_ui_actions_independently() {
        let shared = Shared::default();
        let mut engine = Engine::new(8000).unwrap();
        let mut batch =
            CommandBatch::new(&[AudioCommand::Volume(0.2), AudioCommand::Transport(false)])
                .unwrap();
        batch.start_at = Some(0.0);
        shared.volume.store(0.7_f64.to_bits(), Ordering::Release);
        shared.master_revision[0].store(1, Ordering::Release);
        let mut pending = Pending {
            batch: Some(Arc::new(batch)),
        };
        pending.tick(&mut engine, &shared, &mut 0);
        assert_eq!(engine.volume, 0.7);
        assert!(!engine.running);
    }

    #[test]
    fn dc_blocker_removes_stereo_offset_at_supported_sample_rates() {
        for sample_rate in [8000, 48_000, 96_000] {
            let mut blocker = DcBlocker::new(sample_rate);
            blocker.configure(true, 0);
            let mut output = [0.0; 2];
            for _ in 0..sample_rate {
                output = blocker.process([0.3, -0.2]);
            }
            assert!(output.iter().all(|sample| sample.abs() < 0.000001));
            blocker.configure(true, 1);
            for _ in 0..100 {
                assert_eq!(blocker.process([0.3, 0.0])[1], 0.0);
            }
        }
    }

    #[test]
    fn dc_blocker_preserves_musical_bass_and_bounds_output() {
        let mut blocker = DcBlocker::new(48_000);
        blocker.configure(true, 0);
        let mut input_energy = 0.0_f64;
        let mut output_energy = 0.0_f64;
        for index in 0..48_000 {
            let sample =
                (std::f64::consts::TAU * 50.0 * f64::from(index) / 48_000.0).sin() as f32 * 0.2;
            let output = blocker.process([sample, sample])[0];
            if index >= 24_000 {
                input_energy += f64::from(sample).powi(2);
                output_energy += f64::from(output).powi(2);
            }
        }
        assert!((0.98..=1.01).contains(&(output_energy / input_energy).sqrt()));
        for sample in [-1.0, 1.0].into_iter().cycle().take(1000) {
            assert!(
                blocker
                    .process([sample; 2])
                    .iter()
                    .all(|sample| sample.is_finite() && sample.abs() <= 1.0)
            );
        }
    }

    #[test]
    fn dc_blocker_bypass_pause_and_reset_discard_filter_history() {
        let mut blocker = DcBlocker::new(48_000);
        assert_eq!(blocker.process([0.3, -0.2]), [0.3, -0.2]);
        blocker.configure(true, 0);
        for _ in 0..1000 {
            blocker.process([0.3, -0.2]);
        }
        blocker.configure(false, 0);
        assert_eq!(blocker.process([0.0; 2]), [0.0; 2]);
        assert_eq!(blocker.process([0.3, -0.2]), [0.3, -0.2]);
        blocker.configure(true, 0);
        assert_eq!(blocker.process([0.3, -0.2]), [0.3, -0.2]);
        blocker.configure(true, 1);
        assert_eq!(blocker.process([0.0; 2]), [0.0; 2]);
    }

    #[test]
    fn reset_ignores_clock_publications_from_the_old_audio_generation() {
        let shared = Shared::default();
        shared.generation.store(1, Ordering::Release);
        shared.position.store(9.0_f64.to_bits(), Ordering::Release);
        shared.seconds.store(18.0_f64.to_bits(), Ordering::Release);
        shared.bpm.store(200.0_f64.to_bits(), Ordering::Release);
        let clock = shared.clock();
        assert_eq!(
            (clock.position, clock.seconds, clock.bpm),
            (0.0, 0.0, 120.0)
        );
        shared.position.store(0.1_f64.to_bits(), Ordering::Release);
        shared.seconds.store(0.2_f64.to_bits(), Ordering::Release);
        shared.bpm.store(120.0_f64.to_bits(), Ordering::Release);
        shared.clock_generation.store(1, Ordering::Release);
        let clock = shared.clock();
        assert_eq!((clock.position, clock.seconds), (0.1, 0.2));
    }

    #[test]
    fn cyclic_native_routes_publish_an_error_and_invalidate_queued_commands() {
        let (mut producer, mut consumer) = RingBuffer::new(4);
        let config = crate::engine::EffectConfig::default();
        let batch = Arc::new(
            CommandBatch::new(&[
                AudioCommand::Effect { id: 0, config },
                AudioCommand::Effect { id: 1, config },
                AudioCommand::Connect {
                    id: 0,
                    effect: true,
                    destination: Some(1),
                    gain: 1.0,
                },
                AudioCommand::Connect {
                    id: 1,
                    effect: true,
                    destination: Some(0),
                    gain: 1.0,
                },
            ])
            .unwrap(),
        );
        producer.push(batch.clone()).unwrap();
        producer.push(batch.clone()).unwrap();
        let shared = Shared::default();
        let mut engine = Engine::new(8000).unwrap();
        let mut generation = 0;
        consume(&mut consumer, &mut engine, &shared, &mut generation);
        assert!(shared.command_error.load(Ordering::Acquire));
        assert_eq!(shared.generation.load(Ordering::Acquire), 1);
        consume(&mut consumer, &mut engine, &shared, &mut generation);
        assert_eq!(engine.next_frame(), [0.0; 2]);
        assert_eq!(consumer.slots(), 0);
    }

    #[test]
    fn queued_commands_cannot_overwrite_newer_ui_transport_and_volume() {
        let (mut producer, mut consumer) = RingBuffer::new(4);
        let batch = Arc::new(
            CommandBatch::new(&[
                AudioCommand::Volume(0.1),
                AudioCommand::Transport(false),
                AudioCommand::Tempo(180.0),
            ])
            .unwrap(),
        );
        producer.push(batch.clone()).unwrap();
        let shared = Shared::default();
        shared.volume.store(0.7_f64.to_bits(), Ordering::Release);
        let mut engine = Engine::new(48_000).unwrap();
        consume(&mut consumer, &mut engine, &shared, &mut 0);
        assert!(engine.running);
        assert_eq!(engine.volume, 0.7);
        assert_eq!(engine.bpm(), 180.0);
        assert!(shared.clock().running);
        assert_eq!(shared.clock().volume, 0.7);
    }

    #[test]
    fn t15_kits_steps_and_group_transformations_fit_the_small_audio_stack_at_capacity() {
        let mut runtime = Runtime::new().unwrap();
        runtime.set_sample_rate(8000).unwrap();
        let mut batches = Vec::new();
        let mut add = |source: &str| {
            let program = runtime.evaluate(source).unwrap();
            batches.push(Arc::new(CommandBatch::new(&program.audio).unwrap()));
        };
        add(
            "var kits=[EDrums({voices:8,gain:.02}),EDrums({voices:8,gain:.02})];\
            var synths=Array.from({length:4},()=>Synth[8]({gain:.02,decay:1}));var steps=[];",
        );
        add(
            "kits.forEach(d=>steps.push(Steps({kd:'x...',sd:'.x..',ch:'xX..',oh:'..x.',cp:'.f..',cb:'...x'},d)));",
        );
        for index in 0..4 {
            add(&format!(
                "var score={{}};for(var n=0;n<13;n++)score[n]='f';steps.push(Steps(score,synths[{index}]));"
            ));
        }
        for index in 0..6 {
            add(&format!("steps[{index}].reverse.seq(1,1/4);"));
        }
        check_audio_batches_on_small_stack(batches);
    }

    #[test]
    fn t16_sample_banks_and_live_playback_fit_the_small_audio_stack_at_capacity() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("sample.wav");
        let mut writer = hound::WavWriter::create(
            &path,
            hound::WavSpec {
                channels: 1,
                sample_rate: 8000,
                bits_per_sample: 32,
                sample_format: hound::SampleFormat::Float,
            },
        )
        .unwrap();
        for index in 0..64 {
            writer
                .write_sample((index as f32 * 0.2).sin() * 0.5)
                .unwrap();
        }
        writer.finalize().unwrap();
        let mut runtime = Runtime::new().unwrap();
        runtime.set_base_dir(directory.path().into());
        let mut batches = Vec::new();
        for index in 0..16 {
            let source = format!(
                "{}s.push(Sampler[8](Array(8).fill('sample.wav'),{{loops:1,gain:.02}}));",
                if index == 0 { "var s=[];" } else { "" }
            );
            let program = runtime.evaluate(&source).unwrap();
            batches.push(Arc::new(CommandBatch::new(&program.audio).unwrap()));
        }
        for start in (0..16).step_by(4) {
            let program = runtime
                .evaluate(&format!(
                    "for(var i={start};i<{};i++){{\
                s[i].note.seq([1,-1,.5,-.5],1/64);s[i].rate.seq([1,-1],1/4);\
                s[i].start.seq([0,.25],1/4);s[i].end.seq([1,.75],1/4);}}",
                    start + 4
                ))
                .unwrap();
            batches.push(Arc::new(CommandBatch::new(&program.audio).unwrap()));
        }
        check_audio_batches_on_small_stack(batches);
    }

    fn check_audio_batches_on_small_stack(batches: Vec<Arc<CommandBatch>>) {
        let (mut producer, mut consumer) = RingBuffer::new(32);
        for batch in &batches {
            producer.push(batch.clone()).unwrap();
        }
        let mut engine = Box::new(Engine::new(8000).unwrap());
        std::thread::Builder::new()
            .name("audio-pattern-capacity".into())
            .stack_size(128 * 1024)
            .spawn(move || {
                let shared = Shared::default();
                while consumer.slots() > 0 {
                    consume(&mut consumer, &mut engine, &shared, &mut 0);
                }
                assert!(!shared.command_error.load(Ordering::Acquire));
                let mut peak = 0.0_f32;
                for _ in 0..2000 {
                    for value in engine.next_frame() {
                        assert!(value.is_finite());
                        peak = peak.max(value.abs());
                    }
                }
                assert!(peak > 1e-5);
                assert!(!engine.take_signal_error());
                engine.reset();
                assert_eq!(engine.next_frame(), [0.0; 2]);
            })
            .unwrap()
            .join()
            .unwrap();
        assert!(batches.iter().all(|batch| Arc::strong_count(batch) == 1));
    }
    #[test]
    fn t14_maximum_voice_controls_and_sequences_fit_the_small_audio_stack() {
        let mut runtime = Runtime::new().unwrap();
        runtime.set_sample_rate(8000).unwrap();
        let mut batches = Vec::new();
        let mut add = |source: &str| {
            let program = runtime.evaluate(source).unwrap();
            batches.push(Arc::new(CommandBatch::new(&program.audio).unwrap()));
        };
        add("var s=[];var p=gen(.5),g=gen(.02),d=gen(4000);\
            for(var i=0;i<16;i++)s.push(Synth[8]({gain:.02,decay:1}));");
        for start in (0..16).step_by(2) {
            add(&format!(
                "for(var i={start};i<{};i++)s[i].voices.forEach(v=>{{v.pan=p;v.gain=g;v.decay=d;v.cutoff=p;}});",
                start + 2
            ));
        }
        for start in [0, 4] {
            add(&format!(
                "for(var i={start};i<{};i++)s[i].voices.forEach(v=>v.pan.seq([0,1],1/64));",
                start + 4
            ));
        }
        add("s.forEach(s=>s.chord([0,1,2,3,4,5,6,7]));");
        let (mut producer, mut consumer) = RingBuffer::new(16);
        for batch in &batches {
            producer.push(batch.clone()).unwrap();
        }
        let mut engine = Box::new(Engine::new(8000).unwrap());
        std::thread::Builder::new()
            .name("audio-t14-voices".into())
            .stack_size(128 * 1024)
            .spawn(move || {
                let shared = Shared::default();
                while consumer.slots() > 0 {
                    consume(&mut consumer, &mut engine, &shared, &mut 0);
                }
                assert!(!shared.command_error.load(Ordering::Acquire));
                let mut peak = 0.0_f32;
                for _ in 0..2000 {
                    for value in engine.next_frame() {
                        assert!(value.is_finite());
                        peak = peak.max(value.abs());
                    }
                }
                assert!(peak > 1e-6);
                assert!(!engine.take_signal_error());
                engine.reset();
                assert_eq!(engine.next_frame(), [0.0; 2]);
            })
            .unwrap()
            .join()
            .unwrap();
        assert!(batches.iter().all(|batch| Arc::strong_count(batch) == 1));
    }
    #[test]
    fn maximum_batch_fits_an_audio_thread_stack_and_is_reclaimed_by_the_owner() {
        let (mut producer, mut consumer) = RingBuffer::new(4);
        let commands = vec![AudioCommand::Tempo(150.0); crate::engine::MAX_COMMANDS];
        let batch = Arc::new(CommandBatch::new(&commands).unwrap());
        producer.push(batch.clone()).unwrap();
        let mut engine = Box::new(Engine::new(48_000).unwrap());
        std::thread::Builder::new()
            .name("audio-maximum-batch".into())
            .stack_size(128 * 1024)
            .spawn(move || {
                consume(&mut consumer, &mut engine, &Shared::default(), &mut 0);
                assert_eq!(engine.bpm(), 150.0);
            })
            .unwrap()
            .join()
            .unwrap();
        assert_eq!(Arc::strong_count(&batch), 1);
    }

    #[test]
    fn upstream_example_runs_on_a_small_audio_stack_without_worker_callbacks() {
        let program = Runtime::new()
            .unwrap()
            .evaluate(include_str!("../examples/acid-dorian.js"))
            .unwrap();
        assert!(!program.has_onframe);
        let batch = Arc::new(CommandBatch::new(&program.audio).unwrap());
        let (mut producer, mut consumer) = RingBuffer::new(4);
        producer.push(batch.clone()).unwrap();
        let mut engine = Box::new(Engine::new(8000).unwrap());
        std::thread::Builder::new()
            .name("audio-upstream-example".into())
            .stack_size(128 * 1024)
            .spawn(move || {
                let shared = Shared::default();
                consume(&mut consumer, &mut engine, &shared, &mut 0);
                assert!(!shared.command_error.load(Ordering::Acquire));
                let mut peak = 0.0_f32;
                for _ in 0..8000 {
                    for sample in engine.next_frame() {
                        assert!(sample.is_finite());
                        peak = peak.max(sample.abs());
                    }
                }
                assert!(peak > 0.001);
            })
            .unwrap()
            .join()
            .unwrap();
        assert_eq!(Arc::strong_count(&batch), 1);
    }
    #[test]
    fn buses_and_variadic_chains_fit_the_small_audio_stack() {
        let program = Runtime::new()
            .unwrap()
            .evaluate(
                "var out=Bus2();var bus=Bus2().fx.add(Distortion(),Delay({time:ms(1),mix:.25}));\
             bus.connect(out);Synth().connect(bus).note(0);",
            )
            .unwrap();
        let batch = Arc::new(CommandBatch::new(&program.audio).unwrap());
        let (mut producer, mut consumer) = RingBuffer::new(4);
        producer.push(batch.clone()).unwrap();
        let mut engine = Box::new(Engine::new(8000).unwrap());
        std::thread::Builder::new()
            .name("audio-bus-chains".into())
            .stack_size(128 * 1024)
            .spawn(move || {
                let shared = Shared::default();
                consume(&mut consumer, &mut engine, &shared, &mut 0);
                assert!(!shared.command_error.load(Ordering::Acquire));
                let mut peak = 0.0_f32;
                for _ in 0..2000 {
                    for sample in engine.next_frame() {
                        assert!(sample.is_finite());
                        peak = peak.max(sample.abs());
                    }
                }
                assert!(peak > 0.001);
            })
            .unwrap()
            .join()
            .unwrap();
        assert_eq!(Arc::strong_count(&batch), 1);
    }
    #[test]
    fn t10_fades_and_crusher_controls_fit_the_small_audio_stack_at_effect_capacity() {
        let program = Runtime::new()
            .unwrap()
            .evaluate(
                "var s=Synth({decay:1}),fx=[];for(var i=0;i<8;i++){\
             var b=BitCrusher({sampleRate:.5,bitDepth:.5});\
             b.sampleRate.seq(Array(64).fill(.5),1/64);\
             b.bitDepth.seq(Array(64).fill(.25),1/64);\
             b.gain.fade(0,1,1/4);b.pan.seq([0],1/64);fx.push(b);}\
             s.fx.add(...fx).note(0);s.loudness.fade(0,null,1/4);",
            )
            .unwrap();
        let batch = Arc::new(CommandBatch::new(&program.audio).unwrap());
        let (mut producer, mut consumer) = RingBuffer::new(4);
        producer.push(batch.clone()).unwrap();
        let mut engine = Box::new(Engine::new(8000).unwrap());
        std::thread::Builder::new()
            .name("t10-audio-effect-capacity".into())
            .stack_size(128 * 1024)
            .spawn(move || {
                let shared = Shared::default();
                consume(&mut consumer, &mut engine, &shared, &mut 0);
                assert!(!shared.command_error.load(Ordering::Acquire));
                for _ in 0..8000 {
                    assert!(
                        engine
                            .next_frame()
                            .iter()
                            .all(|sample| sample.is_finite() && sample.abs() <= 1.0)
                    );
                }
                engine.reset();
                assert_eq!(engine.next_frame(), [0.0; 2]);
            })
            .unwrap()
            .join()
            .unwrap();
        assert_eq!(Arc::strong_count(&batch), 1);
    }

    #[test]
    fn maximum_patterns_and_stop_fit_the_small_audio_stack() {
        let program = Runtime::new()
            .unwrap()
            .evaluate(
                "var s=Synth[8]({decay:1});s.note.seq(Array(64).fill(0),1/32);\
             s.chord.seq(Array(64).fill([0,2,4,7,9,11,14,16]),1/32);\
             s.gain.seq(Array(64).fill(.1),1/32);\
             Theory.degree.seq(Array(64).fill('I'),1/32);\
             s.fx.add(Distortion(),Delay({time:ms(1),mix:.25}));",
            )
            .unwrap();
        let batch = Arc::new(CommandBatch::new(&program.audio).unwrap());
        let (mut producer, mut consumer) = RingBuffer::new(4);
        producer.push(batch.clone()).unwrap();
        let mut engine = Box::new(Engine::new(8000).unwrap());
        let stop = Box::new(AudioCommand::Stop { id: 0 });
        std::thread::Builder::new()
            .name("audio-maximum-patterns".into())
            .stack_size(128 * 1024)
            .spawn(move || {
                let shared = Shared::default();
                consume(&mut consumer, &mut engine, &shared, &mut 0);
                assert!(!shared.command_error.load(Ordering::Acquire));
                let mut peak = 0.0_f32;
                for _ in 0..2000 {
                    for sample in engine.next_frame() {
                        assert!(sample.is_finite() && sample.abs() <= 1.0);
                        peak = peak.max(sample.abs());
                    }
                }
                assert!(peak > 0.001);
                engine.apply_ref(&stop).unwrap();
                engine.reset();
                assert_eq!(engine.next_frame(), [0.0; 2]);
            })
            .unwrap()
            .join()
            .unwrap();
        assert_eq!(Arc::strong_count(&batch), 1);
    }
    #[test]
    fn extended_synthesis_controls_fit_the_small_audio_stack_at_instrument_capacity() {
        let mut runtime = Runtime::new().unwrap();
        let (mut producer, mut consumer) = RingBuffer::new(8);
        let mut batches = Vec::new();
        for _ in 0..4 {
            let program = runtime.evaluate(
                "var m=Monosynth[8]({waveform:'pwm',useADSR:true,shape:'exponential',cutoff:.2});\
                 m.pulsewidth=gen(.5+cycle(1)*.4);m.detune2=-.5;m.detune3=1;\
                 m.sustainTime=ms(50);m.filterMult=2;m.loudness=2;m.loudnessV.seq([.5,1]);m.chord([0,2,4,7,9,11,14,16]);\
                 m.notec.seq([-.5,0,.5,6.5],1/16);\
                 var f=FM[8]();f.index=gen(4+cycle(1)*3);f.feedback=.5;f.cmRatio=3;f.notef.seq([100,gen(200),400],1/16);\
                 var p=Pluck[8]();p.blend=gen(.5+cycle(1)*.5);p.note(0);\
                 Synth[8]({antialias:false,filterModel:4,filterMode:2,cutoff:.5,Q:1,decay:1}).note(0);"
            ).unwrap();
            let batch = Arc::new(CommandBatch::new(&program.audio).unwrap());
            producer.push(batch.clone()).unwrap();
            batches.push(batch);
        }
        let mut engine = Box::new(Engine::new(8000).unwrap());
        std::thread::Builder::new()
            .name("audio-extended-controls".into())
            .stack_size(128 * 1024)
            .spawn(move || {
                let shared = Shared::default();
                consume(&mut consumer, &mut engine, &shared, &mut 0);
                assert!(!shared.command_error.load(Ordering::Acquire));
                let mut peak = 0.0_f32;
                for _ in 0..2000 {
                    for sample in engine.next_frame() {
                        assert!(sample.is_finite() && sample.abs() <= 1.0);
                        peak = peak.max(sample.abs());
                    }
                }
                assert!(peak > 0.001);
                engine.reset();
                assert_eq!(engine.next_frame(), [0.0; 2]);
            })
            .unwrap()
            .join()
            .unwrap();
        assert!(batches.iter().all(|batch| Arc::strong_count(batch) == 1));
    }

    #[test]
    fn t21_tidal_programs_fit_the_small_audio_stack_at_sequence_capacity() {
        let mut runtime = Runtime::new().unwrap();
        let mut engine = Box::new(Engine::new(8000).unwrap());
        for command in runtime
            .evaluate("var synths=[];for(var i=0;i<16;i++)synths.push(Synth());")
            .unwrap()
            .audio
        {
            engine.apply(command).unwrap();
        }
        let program=runtime.evaluate("for(var i=0;i<16;i++){synths[i].note.tidal('0*64');\
            synths[i].gain.tidal('.1 .2*63');synths[i].pan.tidal('.1 .2*63');synths[i].cutoff.tidal('.1 .2*63');}").unwrap();
        let batch = Arc::new(CommandBatch::new(&program.audio).unwrap());
        let (mut producer, mut consumer) = RingBuffer::new(4);
        producer.push(batch.clone()).unwrap();
        std::thread::Builder::new()
            .stack_size(128 * 1024)
            .spawn(move || {
                let shared = Shared::default();
                consume(&mut consumer, &mut engine, &shared, &mut 0);
                assert!(!shared.command_error.load(Ordering::Acquire));
                for _ in 0..1000 {
                    assert!(engine.next_frame().iter().all(|sample| sample.is_finite()));
                }
                engine.reset();
                assert_eq!(engine.next_frame(), [0.0; 2]);
            })
            .unwrap()
            .join()
            .unwrap();
        assert_eq!(Arc::strong_count(&batch), 1);
    }

    #[test]
    fn urgent_stop_bypasses_full_queue_and_discards_stale_batches() {
        let (mut producer, mut consumer) = RingBuffer::new(4);
        let program = Runtime::new()
            .unwrap()
            .evaluate("Synth().note.seq([0],1/4);")
            .unwrap();
        let batch = Arc::new(CommandBatch::new(&program.audio).unwrap());
        for _ in 0..4 {
            producer.push(batch.clone()).unwrap();
        }
        assert!(producer.push(batch.clone()).is_err());
        let shared = Shared::default();
        shared.generation.store(1, Ordering::Release);
        let mut engine = Engine::new(48_000).unwrap();
        let mut generation = 0;
        consume(&mut consumer, &mut engine, &shared, &mut generation);
        assert_eq!(engine.next_frame(), [0.0; 2]);
        assert!(consumer.pop().is_err());
        assert_eq!(shared.acknowledged.load(Ordering::Acquire), 1);
        let mut next = CommandBatch::new(&program.audio).unwrap();
        next.generation = 1;
        let next = Arc::new(next);
        producer.push(next.clone()).unwrap();
        consume(&mut consumer, &mut engine, &shared, &mut generation);
        assert!((0..1000).any(|_| engine.next_sample().abs() > 0.001));
    }
    #[test]
    fn t11_signal_publication_rejects_partial_and_stale_generations() {
        let shared = Shared::default();
        let mut engine = Engine::new(8000).unwrap();
        for command in Runtime::new().unwrap().evaluate("gen(.5);").unwrap().audio {
            engine.apply(command).unwrap();
        }
        engine.next_frame();
        shared.publish_signals(engine.signal_snapshot());
        assert_eq!(shared.signal_snapshot().unwrap().values[0], Some(0.5));
        shared.signal_epoch.fetch_add(1, Ordering::AcqRel);
        assert!(shared.signal_snapshot().is_none());
        shared.signal_epoch.fetch_add(1, Ordering::Release);
        shared.generation.store(1, Ordering::Release);
        assert!(shared.signal_snapshot().is_none());
    }

    #[test]
    fn t22_analysis_publication_rejects_partial_and_stale_generations() {
        let shared = Shared::default();
        let mut snapshot = crate::analysis::Snapshot {
            fft_version: 3,
            ..Default::default()
        };
        snapshot.values[0] = 0.5;
        snapshot.versions[0] = 2;
        snapshot.bands[1] = 0.25;
        shared.publish_analysis(snapshot);
        assert_eq!(shared.analysis_snapshot(), Some(snapshot));
        assert_eq!(shared.clock().analysis, Some(snapshot));
        shared.signal_epoch.fetch_add(1, Ordering::AcqRel);
        assert!(shared.analysis_snapshot().is_none());
        shared.signal_epoch.fetch_add(1, Ordering::Release);
        shared.generation.store(1, Ordering::Release);
        assert!(shared.analysis_snapshot().is_none());
        assert!(shared.clock().analysis.is_none());
        shared.publish_analysis(crate::analysis::Snapshot::default());
        shared.clock_generation.store(1, Ordering::Release);
        assert_eq!(
            shared.analysis_snapshot(),
            Some(crate::analysis::Snapshot::default())
        );
    }

    #[test]
    fn inspection_publication_rejects_partial_and_stale_generations() {
        let shared = Shared::default();
        let mut snapshot = crate::inspection::Snapshot::default();
        snapshot.samples[0] = crate::inspection::Sample {
            request: 7,
            mask: crate::inspection::VALID | 1,
            seconds: 0.25,
            ..Default::default()
        };
        snapshot.samples[0].values[0] = 0.8;
        shared.publish_inspections(snapshot);
        let sample = shared.inspection_snapshot().unwrap().samples[0];
        assert_eq!(sample.request, 7);
        assert_eq!(sample.seconds, 0.25);
        assert_eq!(
            sample.value(crate::engine::Parameter::Gain, false),
            Some(0.8)
        );
        shared.signal_epoch.fetch_add(1, Ordering::AcqRel);
        assert!(shared.inspection_snapshot().is_none());
        shared.signal_epoch.fetch_add(1, Ordering::Release);
        shared.generation.store(1, Ordering::Release);
        assert!(shared.inspection_snapshot().is_none());
        shared.publish_inspections(crate::inspection::Snapshot::default());
        shared.clock_generation.store(1, Ordering::Release);
        assert!(
            shared
                .inspection_snapshot()
                .unwrap()
                .samples
                .iter()
                .all(|sample| sample.request == 0)
        );
    }

    #[test]
    fn t11_shared_graphs_connections_and_parameter_sequences_fit_the_small_audio_stack() {
        let mut runtime = Runtime::new().unwrap();
        let mut engine = Box::new(Engine::new(8000).unwrap());
        for command in runtime
            .evaluate("var s=Synth();s.note(0);var graphs=[];")
            .unwrap()
            .audio
        {
            engine.apply(command).unwrap();
        }
        let mut batches = Vec::new();
        for _ in 0..2 {
            let program = runtime
                .evaluate(
                    "for(var i=0;i<32;i++){var a=gen(beats(4));a.connect(s.gain);graphs.push(a);}",
                )
                .unwrap();
            batches.push(Arc::new(CommandBatch::new(&program.audio).unwrap()));
        }
        for start in [0, 32] {
            let program = runtime
                .evaluate(&format!(
                    "for(var i={start};i<{};i++)graphs[i].p0.seq([.5,1],1/16);",
                    start + 32
                ))
                .unwrap();
            batches.push(Arc::new(CommandBatch::new(&program.audio).unwrap()));
        }
        let (mut producer, mut consumer) = RingBuffer::new(8);
        for batch in &batches {
            producer.push(batch.clone()).unwrap();
        }
        std::thread::Builder::new()
            .name("t11-shared-audio-capacity".into())
            .stack_size(128 * 1024)
            .spawn(move || {
                let shared = Shared::default();
                consume(&mut consumer, &mut engine, &shared, &mut 0);
                assert!(!shared.command_error.load(Ordering::Acquire));
                for _ in 0..1000 {
                    assert!(engine.next_frame().iter().all(|sample| sample.is_finite()));
                    shared.publish_signals(engine.signal_snapshot());
                }
                assert!(!engine.take_signal_error());
                assert_eq!(engine.signal_snapshot().values.iter().flatten().count(), 64);
                engine.reset();
                assert!(engine.signal_snapshot().values.iter().all(Option::is_none));
            })
            .unwrap()
            .join()
            .unwrap();
        assert!(batches.iter().all(|batch| Arc::strong_count(batch) == 1));
    }

    #[test]
    fn t12_random_patterns_fit_the_small_audio_stack_at_sequence_capacity() {
        let mut runtime = Runtime::new().unwrap();
        let mut engine = Box::new(Engine::new(8000).unwrap());
        for command in runtime
            .evaluate("Gibber.seed=42;var s=Synth[8]();")
            .unwrap()
            .audio
        {
            engine.apply(command).unwrap();
        }
        let mut batches = Vec::new();
        for start in [0, 4] {
            let program=runtime.evaluate(&format!("for(var i={start};i<{};i++){{\
                s.note.seq([Rndi(0,7),Rndi(0,7),Rndi(0,7),Rndi(0,7),Rndi(0,7),Rndi(0,7),Rndi(0,7),Rndi(0,7)].rnd(),[1/64,1/128].rnd(),i);\
                s.chord.seq(Rndi(0,7,8),Rndf(1/128,1/64),i);\
                for(var property of ['gain','pan','pulsewidth','loudness','filterMult','glide'])s[property].seq(Rndf(.1,.5),1/64,i);\
            }}",start+4)).unwrap();
            batches.push(Arc::new(CommandBatch::new(&program.audio).unwrap()));
        }
        let (mut producer, mut consumer) = RingBuffer::new(4);
        for batch in &batches {
            producer.push(batch.clone()).unwrap();
        }
        std::thread::Builder::new()
            .name("t12-random-capacity".into())
            .stack_size(128 * 1024)
            .spawn(move || {
                let shared = Shared::default();
                consume(&mut consumer, &mut engine, &shared, &mut 0);
                assert!(!shared.command_error.load(Ordering::Acquire));
                for _ in 0..1000 {
                    assert!(engine.next_frame().iter().all(|value| value.is_finite()));
                }
                engine.reset();
            })
            .unwrap()
            .join()
            .unwrap();
        assert!(batches.iter().all(|batch| Arc::strong_count(batch) == 1));
    }
    #[test]
    fn t13_live_patterns_and_replacements_fit_the_small_audio_stack_at_capacity() {
        let mut runtime = Runtime::new().unwrap();
        runtime.evaluate("var live=[],owners=[];").unwrap();
        let mut batches = Vec::new();
        for _ in 0..4 {
            let program = runtime
                .evaluate(
                    "for(var i=0;i<4;i++){\
                var s=Synth[8](),n=Array(64).fill([0,2,4,7,9,11,14,16]);\
                s.chord.seq(n,1/64);s.note.seq(Array(64).fill(0),1/64);\
                s.gain.seq(Array(64).fill(.1),1/64);s.pan.seq(Array(64).fill(.5),1/64);\
                owners.push(s);live.push(n);}",
                )
                .unwrap();
            batches.push(Arc::new(CommandBatch::new(&program.audio).unwrap()));
        }
        for start in [0, 4, 8, 12] {
            let program = runtime
                .evaluate(&format!(
                    "for(var i={start};i<{};i++){{\
                var n=live[i];n.rotate.seq(1,1/64);n.reverse.seq(1,1/64);\
                n.set.seq(Array(8).fill(Array(64).fill([0,2,4,7,9,11,14,16])),1/64);\
                n.reset.seq(1,1/64);}}",
                    start + 4
                ))
                .unwrap();
            batches.push(Arc::new(CommandBatch::new(&program.audio).unwrap()));
        }
        let clear = runtime.evaluate("Gibber.clear();").unwrap();
        let clear = Arc::new(CommandBatch::new(&clear.audio).unwrap());
        let (mut producer, mut consumer) = RingBuffer::new(16);
        for batch in &batches {
            producer.push(batch.clone()).unwrap();
        }
        producer.push(clear.clone()).unwrap();
        let mut engine = Box::new(Engine::new(8000).unwrap());
        std::thread::Builder::new()
            .name("t13-live-pattern-capacity".into())
            .stack_size(128 * 1024)
            .spawn(move || {
                let shared = Shared::default();
                consume(&mut consumer, &mut engine, &shared, &mut 0);
                consume(&mut consumer, &mut engine, &shared, &mut 0);
                assert!(!shared.command_error.load(Ordering::Acquire));
                let mut peak = 0.0_f32;
                for _ in 0..1000 {
                    for sample in engine.next_frame() {
                        assert!(sample.is_finite());
                        peak = peak.max(sample.abs());
                    }
                    assert!(!engine.take_signal_error());
                }
                assert!(peak > 0.001);
                consume(&mut consumer, &mut engine, &shared, &mut 0);
                assert!(!shared.command_error.load(Ordering::Acquire));
                assert_eq!(engine.next_frame(), [0.0; 2]);
            })
            .unwrap()
            .join()
            .unwrap();
        assert!(batches.iter().all(|batch| Arc::strong_count(batch) == 1));
        assert_eq!(Arc::strong_count(&clear), 1);
    }
}
