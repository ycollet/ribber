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
    Pentatonic,
    Chromatic,
}

impl Scale {
    fn intervals(self) -> &'static [i32] {
        match self {
            Self::Minor => &[0, 2, 3, 5, 7, 8, 10],
            Self::Major => &[0, 2, 4, 5, 7, 9, 11],
            Self::Dorian => &[0, 2, 3, 5, 7, 9, 10],
            Self::Pentatonic => &[0, 2, 4, 7, 9],
            Self::Chromatic => &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
        }
    }

    pub fn frequency(self, root: u8, degree: i32) -> f64 {
        let intervals = self.intervals();
        let count = intervals.len() as i32;
        let midi = i32::from(root)
            + degree.div_euclid(count) * 12
            + intervals[degree.rem_euclid(count) as usize];
        440.0 * 2.0_f64.powf(f64::from(midi - 69) / 12.0)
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
