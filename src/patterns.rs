use crate::tidal::{Cursor, Program};

pub fn tidal(source: &str, cycle_duration: f64) -> Result<(Vec<Option<i32>>, Vec<f64>), String> {
    tidal_with_limit(source, cycle_duration, 28)
}

pub fn tidal_with_limit(
    source: &str,
    cycle_duration: f64,
    degree_limit: i32,
) -> Result<(Vec<Option<i32>>, Vec<f64>), String> {
    if !(1..=128).contains(&degree_limit) {
        return Err("Tidal degree limit must be from 1 to 128".into());
    }
    expand(source, cycle_duration, None, degree_limit)
}

pub fn drum_tidal(
    source: &str,
    cycle_duration: f64,
    drum: usize,
) -> Result<(Vec<Option<i32>>, Vec<f64>), String> {
    drum_tidal_with_kit(source, cycle_duration, drum, 4)
}

pub(crate) fn drum_tidal_with_kit(
    source: &str,
    cycle_duration: f64,
    drum: usize,
    count: usize,
) -> Result<(Vec<Option<i32>>, Vec<f64>), String> {
    expand(source, cycle_duration, Some((drum, count)), 28)
}

fn expand(
    source: &str,
    cycle_duration: f64,
    drum: Option<(usize, usize)>,
    degree_limit: i32,
) -> Result<(Vec<Option<i32>>, Vec<f64>), String> {
    let limit = f64::from(degree_limit);
    let program = Program::compile(
        source,
        cycle_duration,
        (-limit, limit),
        true,
        drum,
        0,
        false,
    )?;
    let mut cursor = Cursor::default();
    let mut notes = Vec::new();
    let mut durations = Vec::new();
    let mut elapsed = 0.0;
    let end = f64::from(program.period) * cycle_duration;
    while elapsed + 1e-10 < end {
        let step = cursor.next(&program);
        notes.push(step.value.map(|value| value as i32));
        durations.push(step.duration);
        elapsed += step.duration;
    }
    Ok((notes, durations))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t15_open_hats_and_electronic_tracks_share_parallel_tidal_boundaries() {
        let source = "[kd,oh] [sd,cp,cb]";
        let (kick, timing) = drum_tidal_with_kit(source, 1.0, 0, 6).unwrap();
        assert_eq!(kick, [Some(0), None]);
        for index in [1, 3, 4, 5] {
            let (notes, durations) = drum_tidal_with_kit(source, 1.0, index, 6).unwrap();
            assert_eq!(durations, timing);
            assert_eq!(
                notes,
                if index == 3 {
                    vec![Some(0), None]
                } else {
                    vec![None, Some(0)]
                }
            );
        }
        assert!(drum_tidal("[kd,cp]", 1.0, 0).is_err());
        assert_eq!(drum_tidal("ch oh", 1.0, 3).unwrap().0, [None, Some(0)]);
    }

    #[test]
    fn subdivisions_repetitions_rests_and_alternation_preserve_cycle_duration() {
        let (notes, durations) = tidal("0 [2 4] ~ <7 9>*2", 1.0).unwrap();
        assert_eq!(notes, [Some(0), Some(2), Some(4), None, Some(7), Some(9)]);
        assert_eq!(durations.iter().sum::<f64>(), 1.0);
        assert_eq!(durations[1], 1.0 / 8.0);
    }

    #[test]
    fn malformed_and_unbounded_patterns_are_errors() {
        for source in [
            "",
            "[]",
            "[0",
            "0]",
            "0*0",
            "0*100",
            "hello",
            "29",
            "[[0*16]*16]*16",
            "<0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16>",
        ] {
            assert!(tidal(source, 1.0).is_err(), "{source}");
        }
    }

    #[test]
    fn drum_groups_trigger_parallel_voices_on_the_same_boundaries() {
        let source = "kd [kd, sd] kd [kd, sd]";
        let (kick, durations) = drum_tidal(source, 1.0, 0).unwrap();
        let (snare, snare_durations) = drum_tidal(source, 1.0, 1).unwrap();
        assert_eq!(kick, [Some(0); 4]);
        assert_eq!(snare, [None, Some(0), None, Some(0)]);
        assert_eq!(durations, [0.25; 4]);
        assert_eq!(snare_durations, durations);
        let (hat, _) = drum_tidal(source, 1.0, 2).unwrap();
        assert!(hat.iter().all(Option::is_none));
        assert_eq!(drum_tidal("[kd sd, kd]", 1.0, 0).unwrap().1, [0.5, 0.5]);
        for source in ["[kd,]", "[,sd]", "[kd", "unknown", "[kd, sd]*0"] {
            assert!(drum_tidal(source, 1.0, 0).is_err(), "{source}");
        }
        assert_eq!(drum_tidal("kd,sd", 1.0, 0).unwrap().0, [Some(0)]);
    }
}
