use super::*;
use crate::soundfont::{Bank, Spec, parser};
use std::{io::Cursor, sync::Arc};

#[allow(dead_code)]
#[path = "../../tests/common/soundfont.rs"]
mod fixture;

fn instrument(mode: u16) -> Arc<Instrument> {
    let bytes = fixture::velocity_bytes(mode);
    let bank = Arc::new(Bank {
        bytes: bytes.len(),
        font: rustysynth::SoundFont::new(&mut Cursor::new(bytes)).unwrap(),
    });
    parser::compile(
        &Spec {
            file: "synthetic.sf2".into(),
            license: "synthetic-license.txt".into(),
            name: "Synthetic".into(),
            source: String::new(),
            program: 0,
            preset_bank: 0,
        },
        bank,
    )
    .unwrap()
}

fn frequency(key: f64) -> f64 {
    440.0 * 2.0f64.powf((key - 69.0) / 12.0)
}

#[test]
fn velocity_regions_and_unmatched_notes_use_the_parsed_selection_table() {
    let instrument = instrument(1);
    let mut peaks = Vec::new();
    for velocity in [0.25, 0.75] {
        let mut voice = Voice::default();
        voice.trigger(&instrument, frequency(60.0), velocity);
        peaks.push(
            (0..256)
                .map(|_| {
                    voice
                        .sample(&instrument, 8000.0, frequency(60.0), false)
                        .unwrap()
                        .abs()
                })
                .fold(0.0, f64::max),
        );
    }
    assert!((peaks[1] / peaks[0] - 2.0).abs() < 0.01);
    let mut voice = Voice::default();
    voice.trigger(&instrument, frequency(60.0), 1.0);
    assert_eq!(
        voice.sample(&instrument, 8000.0, frequency(60.0), false),
        None
    );
}

#[test]
fn continuous_loops_and_note_off_loops_have_distinct_release_behavior() {
    for mode in [0, 1, 3] {
        let instrument = instrument(mode);
        let mut voice = Voice::default();
        voice.trigger(&instrument, frequency(60.0), 0.25);
        let mut last = None;
        for _ in 0..256 {
            last = voice.sample(&instrument, 8000.0, frequency(60.0), false);
        }
        assert_eq!(last.is_some(), mode != 0);
        for _ in 0..256 {
            last = voice.sample(&instrument, 8000.0, frequency(60.0), true);
        }
        assert_eq!(last.is_some(), mode == 1);
    }
}

#[test]
fn root_key_output_rate_and_pitch_changes_control_resampling() {
    let instrument = instrument(1);
    let mut voice = Voice::default();
    voice.trigger(&instrument, frequency(72.0), 0.25);
    voice.sample(&instrument, 16000.0, frequency(72.0), false);
    assert!((voice.layers[0].position - 1.0).abs() < 1e-10);
    voice.sample(&instrument, 8000.0, frequency(72.0), false);
    assert!((voice.layers[0].position - 3.0).abs() < 1e-10);
    voice.sample(&instrument, 8000.0, frequency(84.0), false);
    assert!((voice.layers[0].position - 7.0).abs() < 1e-10);
}
