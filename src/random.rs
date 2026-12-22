use serde::{Deserialize, Serialize};

use crate::engine::MAX_PATTERN;

const MAX_GENERATORS: usize = 8;

fn one() -> f64 {
    1.0
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Generator {
    pub min: f64,
    pub max: f64,
    pub count: usize,
    pub integer: bool,
    pub can_repeat: bool,
    pub seed: u32,
    #[serde(default = "one")]
    pub scale: f64,
    #[serde(default)]
    pub bias: f64,
}

impl Generator {
    pub fn bounds(self) -> (f64, f64) {
        (
            self.min * self.scale + self.bias,
            self.max * self.scale + self.bias,
        )
    }

    pub fn validate(self, min: f64, max: f64, count: usize) -> Result<(), String> {
        if !min.is_finite() || !max.is_finite() || min > max {
            return Err("Random targets require finite, ordered bounds".into());
        }
        if !self.min.is_finite()
            || !self.max.is_finite()
            || self.min > self.max
            || self.min.abs().max(self.max.abs()) > 1_000_000.0
            || !self.scale.is_finite()
            || self.scale <= 0.0
            || !self.bias.is_finite()
        {
            return Err("Random generators require finite, ordered bounds".into());
        }
        if self.count == 0 || self.count > count || self.count > MAX_PATTERN {
            return Err(format!("Random generators require one to {count} values"));
        }
        if self.integer && (self.min.fract() != 0.0 || self.max.fract() != 0.0) {
            return Err("Integer random generators require integer bounds".into());
        }
        let (low, high) = self.bounds();
        if !low.is_finite() || !high.is_finite() || low < min || high > max {
            return Err(format!(
                "Random range [{low}, {high}] exceeds [{min}, {max}]"
            ));
        }
        if !self.can_repeat {
            let impossible = if self.integer {
                self.count as f64 > self.max - self.min + 1.0
            } else {
                let mut value = self.min;
                for _ in 1..self.count {
                    value = value.next_up();
                }
                value > self.max
            };
            if impossible {
                return Err("Random range cannot supply the requested unique values".into());
            }
        }
        Ok(())
    }

    pub fn sample(self, state: &mut u32, output: &mut [f64]) {
        let mut chosen = [0.0; MAX_PATTERN];
        let mut sorted = [0.0; MAX_PATTERN];
        for index in 0..self.count {
            let unit = next(state);
            let mut value = if self.integer {
                let width = self.max - self.min;
                if width == 0.0 {
                    self.min
                } else if self.can_repeat {
                    self.min + (unit * width + 0.5).floor()
                } else {
                    let weight = |value: f64| {
                        if value == self.min || value == self.max {
                            0.5
                        } else {
                            1.0
                        }
                    };
                    let removed: f64 = sorted[..index].iter().map(|value| weight(*value)).sum();
                    let mut location = unit * (width - removed);
                    for previous in &sorted[..index] {
                        let start = (*previous - self.min - 0.5).max(0.0);
                        if location >= start {
                            location += weight(*previous);
                        }
                    }
                    self.min + (location + 0.5).floor()
                }
            } else {
                self.min + unit * (self.max - self.min)
            };
            if !self.can_repeat && chosen[..index].contains(&value) {
                value = self.min;
                while chosen[..index].contains(&value) {
                    value = if self.integer {
                        value + 1.0
                    } else {
                        value.next_up()
                    };
                }
            }
            chosen[index] = value;
            let position = sorted[..index].partition_point(|previous| *previous < value);
            sorted.copy_within(position..index, position + 1);
            sorted[position] = value;
            output[index] = value * self.scale + self.bias;
        }
    }
}

pub fn next(state: &mut u32) -> f64 {
    *state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    let mut value = *state;
    value = (value ^ (value >> 16)).wrapping_mul(0x7feb_352d);
    value = (value ^ (value >> 15)).wrapping_mul(0x846c_a68b);
    f64::from(value ^ (value >> 16)) / 4_294_967_296.0
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RawPattern {
    #[serde(default)]
    pub generators: Vec<Generator>,
    #[serde(default)]
    pub indices: Vec<Option<u8>>,
    #[serde(default)]
    pub values_seed: Option<u32>,
    #[serde(default)]
    pub durations_seed: Option<u32>,
    #[serde(default)]
    pub duration_generator: Option<Generator>,
}

#[derive(Clone, Copy, Debug)]
pub struct Pattern {
    generators: [Option<Generator>; MAX_GENERATORS],
    indices: [Option<u8>; MAX_PATTERN],
    values_seed: Option<u32>,
    durations_seed: Option<u32>,
    duration_generator: Option<Generator>,
}

impl Default for Pattern {
    fn default() -> Self {
        Self {
            generators: [None; MAX_GENERATORS],
            indices: [None; MAX_PATTERN],
            values_seed: None,
            durations_seed: None,
            duration_generator: None,
        }
    }
}

impl RawPattern {
    pub fn compile(
        &self,
        entries: usize,
        min: f64,
        max: f64,
        count: usize,
    ) -> Result<Pattern, String> {
        if entries == 0 || entries > MAX_PATTERN {
            return Err("Random patterns require one to 64 entries".into());
        }
        if self.generators.len() > MAX_GENERATORS
            || !self.indices.is_empty() && self.indices.len() != entries
        {
            return Err(
                "Random patterns support eight generators and matching entry indices".into(),
            );
        }
        if !self.generators.is_empty() && self.indices.is_empty() {
            return Err("Random generators require entry indices".into());
        }
        let mut pattern = Pattern {
            values_seed: self.values_seed,
            durations_seed: self.durations_seed,
            duration_generator: self.duration_generator,
            ..Pattern::default()
        };
        for (index, generator) in self.generators.iter().enumerate() {
            generator.validate(min, max, count)?;
            pattern.generators[index] = Some(*generator);
        }
        for (index, generator) in self.indices.iter().enumerate() {
            if generator.is_some_and(|index| usize::from(index) >= self.generators.len()) {
                return Err("Random entry refers to a missing generator".into());
            }
            pattern.indices[index] = *generator;
        }
        if let Some(generator) = self.duration_generator {
            generator.validate(1.0 / 1024.0, 16.0, 1)?;
        }
        Ok(pattern)
    }
}

impl Pattern {
    pub fn active(&self) -> bool {
        self.values_seed.is_some()
            || self.durations_seed.is_some()
            || self.duration_generator.is_some()
            || self.generators.iter().any(Option::is_some)
    }
    pub fn bounds(&self, index: usize) -> Option<(f64, f64)> {
        self.indices[index]
            .and_then(|index| self.generators[usize::from(index)])
            .map(Generator::bounds)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct State {
    generators: [u32; MAX_GENERATORS],
    values: u32,
    durations: u32,
    duration_generator: u32,
}

impl State {
    pub fn new(pattern: &Pattern) -> Self {
        Self {
            generators: std::array::from_fn(|index| {
                pattern.generators[index].map_or(0, |value| value.seed)
            }),
            values: pattern.values_seed.unwrap_or(0),
            durations: pattern.durations_seed.unwrap_or(0),
            duration_generator: pattern.duration_generator.map_or(0, |value| value.seed),
        }
    }
    pub fn index(&mut self, pattern: &Pattern, sequential: usize, count: usize) -> usize {
        if pattern.values_seed.is_some() {
            (next(&mut self.values) * count as f64) as usize
        } else {
            sequential
        }
    }
    pub fn sample(
        &mut self,
        pattern: &Pattern,
        index: usize,
        output: &mut [f64; 8],
    ) -> Option<usize> {
        let index = usize::from(pattern.indices[index]?);
        let generator = pattern.generators[index]?;
        generator.sample(&mut self.generators[index], output);
        Some(generator.count)
    }
    pub fn duration(
        &mut self,
        pattern: &Pattern,
        values: &[f64],
        sequential: usize,
    ) -> (f64, usize) {
        let index = self.duration_index(pattern, sequential, values.len());
        let value = self.generated_duration(pattern).unwrap_or(values[index]);
        (value, index)
    }
    pub fn duration_index(&mut self, pattern: &Pattern, sequential: usize, count: usize) -> usize {
        if pattern.durations_seed.is_some() {
            (next(&mut self.durations) * count as f64) as usize
        } else {
            sequential
        }
    }
    pub fn generated_duration(&mut self, pattern: &Pattern) -> Option<f64> {
        if let Some(generator) = pattern.duration_generator {
            let mut output = [0.0; 1];
            generator.sample(&mut self.duration_generator, &mut output);
            Some(output[0])
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn generator(min: f64, max: f64, count: usize, integer: bool, can_repeat: bool) -> Generator {
        Generator {
            min,
            max,
            count,
            integer,
            can_repeat,
            seed: 42,
            scale: 1.0,
            bias: 0.0,
        }
    }

    #[test]
    fn seeded_samples_repeat_and_integer_endpoints_keep_the_upstream_weights() {
        let generator = generator(0.0, 2.0, 1, true, true);
        let (mut first, mut second) = (42, 42);
        let mut histogram = [0; 3];
        for _ in 0..20_000 {
            let (mut a, mut b) = ([0.0; 1], [0.0; 1]);
            generator.sample(&mut first, &mut a);
            generator.sample(&mut second, &mut b);
            assert_eq!(a, b);
            histogram[a[0] as usize] += 1;
        }
        assert!((4500..5500).contains(&histogram[0]), "{histogram:?}");
        assert!((9500..10500).contains(&histogram[1]), "{histogram:?}");
        assert!((4500..5500).contains(&histogram[2]), "{histogram:?}");
    }

    #[test]
    fn unique_sampling_fills_integer_and_narrow_float_ranges_without_retry_loops() {
        for seed in 0..256 {
            let generator = generator(-4.0, 3.0, 8, true, false);
            generator.validate(-4.0, 3.0, 8).unwrap();
            let mut values = [0.0; 8];
            generator.sample(&mut { seed }, &mut values);
            values.sort_by(f64::total_cmp);
            assert_eq!(values, [-4.0, -3.0, -2.0, -1.0, 0.0, 1.0, 2.0, 3.0]);
        }
        let generator = generator(1.0, 1.0_f64.next_up().next_up(), 3, false, false);
        generator.validate(1.0, 2.0, 3).unwrap();
        let mut values = [0.0; 3];
        generator.sample(&mut 42, &mut values);
        values.sort_by(f64::total_cmp);
        assert_eq!(
            values,
            [1.0, 1.0_f64.next_up(), 1.0_f64.next_up().next_up()]
        );
    }

    #[test]
    fn invalid_ranges_and_impossible_uniqueness_fail_before_sampling() {
        for generator in [
            generator(0.0, 1.0, 3, true, false),
            generator(1.0, 1.0, 2, false, false),
            generator(0.0, 1.0, 0, false, true),
            generator(0.0, 1.0, 65, false, true),
            generator(0.1, 1.0, 1, true, true),
            generator(2.0, 1.0, 1, false, true),
            generator(f64::NAN, 1.0, 1, false, true),
        ] {
            assert!(generator.validate(-10.0, 10.0, 64).is_err());
        }
        generator(0.0, 0.0, 64, true, true)
            .validate(0.0, 1.0, 64)
            .unwrap();
        assert!(RawPattern::default().compile(65, 0.0, 1.0, 1).is_err());
        assert!(
            RawPattern {
                indices: vec![Some(0)],
                ..Default::default()
            }
            .compile(1, 0.0, 1.0, 1)
            .is_err()
        );
        assert!(
            RawPattern {
                duration_generator: Some(generator(0.0, 1.0, 1, false, true)),
                ..Default::default()
            }
            .compile(1, 0.0, 1.0, 1)
            .is_err()
        );
    }

    #[test]
    fn weighted_choices_and_timing_streams_sample_at_each_event() {
        let pattern = RawPattern {
            values_seed: Some(42),
            durations_seed: Some(42),
            ..Default::default()
        }
        .compile(4, 0.0, 1.0, 1)
        .unwrap();
        let mut state = State::new(&pattern);
        let mut weighted = 0;
        let mut short = 0;
        let mut long = 0;
        for _ in 0..10_000 {
            weighted += usize::from(state.index(&pattern, 0, 4) < 3);
            match state.duration(&pattern, &[0.25, 0.5], 0).0 {
                0.25 => short += 1,
                0.5 => long += 1,
                value => panic!("Unexpected duration {value}"),
            }
        }
        assert!((7000..8000).contains(&weighted));
        assert!((4500..5500).contains(&short));
        assert!((4500..5500).contains(&long));
    }
}
