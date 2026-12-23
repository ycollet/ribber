use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Scale {
    #[default]
    #[serde(alias = "aeolian")]
    Minor,
    #[serde(alias = "ionian")]
    Major,
    Dorian,
    Phrygian,
    Lydian,
    Mixolydian,
    Locrian,
    Melodicminor,
    Pentatonic,
    Chromatic,
    #[serde(skip)]
    Unmapped,
}

impl Scale {
    fn intervals(self) -> &'static [i32] {
        match self {
            Self::Minor => &[0, 2, 3, 5, 7, 8, 10],
            Self::Major => &[0, 2, 4, 5, 7, 9, 11],
            Self::Dorian => &[0, 2, 3, 5, 7, 9, 10],
            Self::Phrygian => &[0, 1, 3, 5, 7, 8, 10],
            Self::Lydian => &[0, 2, 4, 6, 7, 9, 11],
            Self::Mixolydian => &[0, 2, 4, 5, 7, 9, 10],
            Self::Locrian => &[0, 1, 3, 5, 6, 8, 10],
            Self::Melodicminor => &[0, 2, 3, 5, 7, 8, 11],
            Self::Pentatonic => &[0, 2, 4, 7, 9],
            Self::Chromatic | Self::Unmapped => &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
        }
    }

    pub fn frequency(self, root: u8, degree: i32) -> f64 {
        Tuning::Et.frequency(root, self, degree, 0)
    }

    pub fn degree_offset(self, degree: i32) -> i32 {
        let intervals = self.intervals();
        let count = intervals.len() as i32;
        degree.div_euclid(count) * 12 + intervals[degree.rem_euclid(count) as usize]
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Tuning {
    #[default]
    Et,
    #[serde(rename = "ji_12")]
    Ji12,
    #[serde(rename = "pyth_12")]
    Pyth12,
    Bach2,
    Slendro,
}

impl Tuning {
    fn frequencies(self) -> &'static [f64] {
        match self {
            Self::Et => &[],
            Self::Ji12 => &[
                261.6255653006,
                279.06726965397,
                294.32876096318,
                313.95067836072,
                327.03195662575,
                348.83408706747,
                366.27579142084,
                392.4383479509,
                418.60090448096,
                436.04260883433,
                470.92601754108,
                490.54793493862,
            ],
            Self::Pyth12 => &[
                261.6255653006,
                279.38237857051,
                294.32876096318,
                310.07474405997,
                331.11985608357,
                348.83408706747,
                372.50983809402,
                392.4383479509,
                419.07356785577,
                441.49314144476,
                465.11211608996,
                496.67978412536,
            ],
            Self::Bach2 => &[
                261.6255653006,
                275.93341798027,
                293.66476791741,
                310.42509491746,
                327.77163799145,
                349.22823143301,
                367.9112241576,
                391.99543598175,
                413.90012676351,
                438.75957425603,
                465.63764214343,
                491.10256480205,
            ],
            Self::Slendro => &[
                261.6255653006,
                298.45295203849,
                346.01554587335,
                398.38689497567,
                455.51656649021,
            ],
        }
    }

    pub fn frequency(self, root: u8, scale: Scale, degree: i32, offset: i32) -> f64 {
        let (index, octave) = if matches!(scale, Scale::Chromatic | Scale::Unmapped) {
            (degree + offset, 0)
        } else {
            let intervals = scale.intervals();
            let count = intervals.len() as i32;
            (
                intervals[degree.rem_euclid(count) as usize] + offset,
                degree.div_euclid(count),
            )
        };
        if matches!(self, Self::Et) {
            return 440.0
                * 2.0_f64.powf(f64::from(i32::from(root) + index + octave * 12 - 69) / 12.0);
        }
        let frequencies = self.frequencies();
        let count = frequencies.len() as i32;
        let tonic = 440.0 * 2.0_f64.powf(f64::from(i32::from(root) - 69) / 12.0);
        tonic
            * (frequencies[index.rem_euclid(count) as usize] / frequencies[0])
            * 2.0_f64.powi(octave + index.div_euclid(count))
    }

    pub fn continuous_frequency(self, root: u8, scale: Scale, degree: f64, offset: i32) -> f64 {
        let lower = degree.floor() as i32;
        let fraction = degree - f64::from(lower);
        let first = self.frequency(root, scale, lower, offset);
        if fraction == 0.0 {
            first
        } else {
            first + (self.frequency(root, scale, lower + 1, offset) - first) * fraction
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PitchKind {
    #[default]
    Degree,
    Continuous,
    Frequency,
    Rate,
    Pick,
}

impl PitchKind {
    pub fn bounds(self, degree_limit: f64) -> (f64, f64) {
        if matches!(self, Self::Pick) {
            (0.0, 7.0)
        } else if matches!(self, Self::Rate) {
            (-16.0, 16.0)
        } else if matches!(self, Self::Frequency) {
            (20.0, 10000.0)
        } else {
            (-degree_limit, degree_limit)
        }
    }
}

pub fn parse_root(name: &str) -> Result<u8, String> {
    if name.len() > 5 || !name.is_ascii() {
        return Err("Root must be a note name such as C3, F#4 or Bb2".into());
    }
    let mut chars = name.chars();
    let semitone = match chars.next() {
        Some('C' | 'c') => 0,
        Some('D' | 'd') => 2,
        Some('E' | 'e') => 4,
        Some('F' | 'f') => 5,
        Some('G' | 'g') => 7,
        Some('A' | 'a') => 9,
        Some('B' | 'b') => 11,
        _ => return Err("Root must start with a note from A to G".into()),
    };
    let remainder: String = chars.collect();
    let (accidental, octave) = if let Some(octave) = remainder.strip_prefix('#') {
        (1, octave)
    } else if let Some(octave) = remainder.strip_prefix('b') {
        (-1, octave)
    } else {
        (0, remainder.as_str())
    };
    let octave: i32 = octave
        .parse()
        .map_err(|_| "Root must include an octave, such as C3")?;
    let midi = (octave + 1) * 12 + semitone + accidental;
    u8::try_from(midi)
        .ok()
        .filter(|note| *note <= 127)
        .ok_or_else(|| "Root must be within MIDI notes 0 to 127".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn modes_and_tunings_match_pinned_frequency_references() {
        for (scale, degrees) in [
            (Scale::Lydian, [0, 2, 4, 6, 7, 9, 11]),
            (Scale::Phrygian, [0, 1, 3, 5, 7, 8, 10]),
            (Scale::Mixolydian, [0, 2, 4, 5, 7, 9, 10]),
            (Scale::Locrian, [0, 1, 3, 5, 6, 8, 10]),
        ] {
            for (degree, semitone) in degrees.into_iter().enumerate() {
                let expected = 440.0 * 2.0_f64.powf(f64::from(semitone) / 12.0);
                assert!((scale.frequency(69, degree as i32) - expected).abs() < 1e-9);
            }
        }
        for (tuning, degree, expected) in [
            (Tuning::Ji12, 4, 550.0),
            (Tuning::Pyth12, 4, 556.875),
            (Tuning::Bach2, 4, 327.77163799145),
            (Tuning::Slendro, 1, 298.45295203849),
        ] {
            let root = if matches!(tuning, Tuning::Ji12 | Tuning::Pyth12) {
                69
            } else {
                60
            };
            assert!((tuning.frequency(root, Scale::Unmapped, degree, 0) - expected).abs() < 1e-8);
        }
        for tuning in [
            Tuning::Et,
            Tuning::Ji12,
            Tuning::Pyth12,
            Tuning::Bach2,
            Tuning::Slendro,
        ] {
            let count = if matches!(tuning, Tuning::Slendro) {
                5
            } else {
                12
            };
            let tonic = tuning.frequency(69, Scale::Unmapped, 0, 0);
            assert!((tuning.frequency(69, Scale::Unmapped, count, 0) - tonic * 2.0).abs() < 1e-9);
            assert!((tuning.frequency(69, Scale::Unmapped, -count, 0) - tonic / 2.0).abs() < 1e-9);
        }
    }
    #[test]
    fn continuous_pitch_interpolates_hertz_across_negative_and_octave_boundaries() {
        let at = |degree| Tuning::Et.continuous_frequency(69, Scale::Major, degree, 0);
        assert!((at(0.5) - (440.0 + 440.0 * 2.0_f64.powf(2.0 / 12.0)) / 2.0).abs() < 1e-9);
        assert!((at(-0.5) - (440.0 + 440.0 * 2.0_f64.powf(-1.0 / 12.0)) / 2.0).abs() < 1e-9);
        assert!((at(6.5) - (880.0 + 440.0 * 2.0_f64.powf(11.0 / 12.0)) / 2.0).abs() < 1e-9);
        assert!(
            (Tuning::Slendro.continuous_frequency(69, Scale::Unmapped, 4.5, 0)
                - (Tuning::Slendro.frequency(69, Scale::Unmapped, 4, 0) + 880.0) / 2.0)
                .abs()
                < 1e-9
        );
    }

    #[test]
    fn roots_accidentals_and_negative_degrees_are_musical() {
        assert_eq!(parse_root("C3").unwrap(), 48);
        assert_eq!(parse_root("F#4").unwrap(), parse_root("Gb4").unwrap());
        assert_eq!(parse_root("C-1").unwrap(), 0);
        assert!(parse_root("C99").is_err());
        assert!(parse_root("hello").is_err());
        assert_eq!(
            Scale::Minor.frequency(48, -7) * 2.0,
            Scale::Minor.frequency(48, 0)
        );
        assert!((Scale::Major.frequency(69, 0) - 440.0).abs() < 1e-9);
        assert!(Scale::Major.frequency(48, 2) > Scale::Minor.frequency(48, 2));
    }
}
