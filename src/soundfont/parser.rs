use super::{Bank, Instrument, LAYERS, MAX_FILE_BYTES, NONE, REGIONS, Spec, Zone};
use std::{
    cell::RefCell,
    fs,
    io::Cursor,
    sync::{Arc, Weak},
    time::SystemTime,
};

type Cached = (std::path::PathBuf, u64, Option<SystemTime>, Weak<Bank>);
thread_local! {static BANKS:RefCell<Vec<Cached>>=const {RefCell::new(Vec::new())};}
thread_local! {static INSTRUMENTS:RefCell<Vec<(Spec,Weak<Instrument>)>>=const {RefCell::new(Vec::new())};}

fn chunks(bytes: &[u8], list: &[u8], depth: usize) -> Result<(), String> {
    if depth > 2 {
        return Err("SF2 lists exceed the supported nesting depth".into());
    }
    let mut offset = 0;
    while offset < bytes.len() {
        if bytes.len() - offset < 8 {
            return Err("Truncated SF2 chunk".into());
        }
        let id = &bytes[offset..offset + 4];
        let size = u32::from_le_bytes(bytes[offset + 4..offset + 8].try_into().unwrap()) as usize;
        let end = offset + 8 + size;
        if end > bytes.len() {
            return Err("SF2 chunk exceeds its container".into());
        }
        let data = &bytes[offset + 8..end];
        if id == b"LIST" {
            if size < 4 {
                return Err("Invalid SF2 list".into());
            }
            chunks(&data[4..], &data[..4], depth + 1)?;
        } else if list == b"pdta" {
            let width = match id {
                b"phdr" => 38,
                b"pbag" | b"ibag" | b"pgen" | b"igen" => 4,
                b"pmod" | b"imod" => 10,
                b"inst" => 22,
                b"shdr" => 46,
                _ => return Err("Unsupported SF2 metadata chunk".into()),
            };
            if size == 0 || !size.is_multiple_of(width) || size / width > 16384 {
                return Err("Invalid or oversized SF2 metadata table".into());
            }
        } else if list == b"sdta" {
            if id == b"sm24" && size > 0 {
                return Err(
                    "Soundfont supports uncompressed 16-bit SF2 samples, not 24-bit or SF3".into(),
                );
            }
            if id == b"smpl" && (size < 4 || !size.is_multiple_of(2) || data.starts_with(b"OggS")) {
                return Err("Soundfont supports uncompressed 16-bit SF2 samples, not SF3".into());
            }
        } else if size > 65536 {
            return Err("SF2 information fields may contain at most 64 KiB".into());
        }
        offset = end + (size & 1);
        if offset > bytes.len() {
            return Err("Missing SF2 chunk padding".into());
        }
    }
    Ok(())
}

pub(super) fn bank(spec: &Spec) -> Result<Arc<Bank>, String> {
    let license =
        fs::metadata(&spec.license).map_err(|e| format!("Cannot read sound bank license: {e}"))?;
    if !license.is_file() || license.len() == 0 || license.len() > 65536 {
        return Err("Sound bank licenses require nonempty text files of at most 64 KiB".into());
    }
    if String::from_utf8(super::read_bounded(
        &spec.license,
        65536,
        "sound bank license",
    )?)
    .map_err(|e| format!("Invalid sound bank license: {e}"))?
    .trim()
    .is_empty()
    {
        return Err("Sound bank license is empty".into());
    }
    let metadata = fs::metadata(&spec.file).map_err(|e| format!("Cannot read SF2 bank: {e}"))?;
    if !metadata.is_file() || metadata.len() > MAX_FILE_BYTES || metadata.len() < 12 {
        return Err("Sound banks require regular SF2 files of at most 64 MiB".into());
    }
    let modified = metadata.modified().ok();
    if let Some(bank) = BANKS.with_borrow(|banks| {
        banks
            .iter()
            .find(|(path, size, time, _)| {
                path == &spec.file && *size == metadata.len() && *time == modified
            })
            .and_then(|(_, _, _, bank)| bank.upgrade())
    }) {
        return Ok(bank);
    }
    let bytes = super::read_bounded(&spec.file, MAX_FILE_BYTES, "SF2 bank")?;
    if bytes.len() < 12
        || bytes.len() as u64 != metadata.len()
        || bytes.len() > MAX_FILE_BYTES as usize
    {
        return Err("SF2 bank changed while loading".into());
    }
    if &bytes[..4] != b"RIFF"
        || &bytes[8..12] != b"sfbk"
        || u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize + 8 != bytes.len()
    {
        return Err("Soundfont requires a complete, uncompressed SF2 bank".into());
    }
    chunks(&bytes[12..], b"sfbk", 0)?;
    let font = std::panic::catch_unwind(|| rustysynth::SoundFont::new(&mut Cursor::new(bytes)))
        .map_err(|_| "SF2 metadata contains invalid references")?
        .map_err(|e| format!("Invalid SF2 bank: {e}"))?;
    if font.get_presets().len() > 1024 || font.get_instruments().len() > 2048 {
        return Err("SF2 banks permit 1024 presets and 2048 instruments".into());
    }
    let bank = Arc::new(Bank {
        font,
        bytes: metadata.len() as usize,
    });
    BANKS.with_borrow_mut(|banks| {
        banks.retain(|(_, _, _, bank)| bank.strong_count() != 0);
        if banks.len() < 16 {
            banks.push((
                spec.file.clone(),
                metadata.len(),
                modified,
                Arc::downgrade(&bank),
            ));
        }
    });
    Ok(bank)
}

pub(super) fn instrument(spec: &Spec) -> Result<Arc<Instrument>, String> {
    compile(spec, bank(spec)?)
}
pub(super) fn compile(spec: &Spec, bank: Arc<Bank>) -> Result<Arc<Instrument>, String> {
    if let Some(data) = INSTRUMENTS.with_borrow(|items| {
        items
            .iter()
            .filter(|(key, _)| key == spec)
            .find_map(|(_, weak)| weak.upgrade().filter(|data| Arc::ptr_eq(&data.bank, &bank)))
    }) {
        return Ok(data);
    }
    if spec.program > 127 || spec.preset_bank > 16383 {
        return Err("Soundfont program or preset bank is outside its native range".into());
    }
    let preset = bank
        .font
        .get_presets()
        .iter()
        .find(|preset| {
            preset.get_patch_number() == i32::from(spec.program)
                && preset.get_bank_number() == i32::from(spec.preset_bank)
        })
        .ok_or("Requested instrument is missing from this SF2 preset bank")?;
    let mut zones = Vec::new();
    for preset_region in preset.get_regions() {
        let instrument = bank
            .font
            .get_instruments()
            .get(preset_region.get_instrument_id())
            .ok_or("Invalid SF2 instrument reference")?;
        for region in instrument.get_regions() {
            let keys = [
                preset_region
                    .get_key_range_start()
                    .max(region.get_key_range_start()),
                preset_region
                    .get_key_range_end()
                    .min(region.get_key_range_end()),
            ];
            let velocities = [
                preset_region
                    .get_velocity_range_start()
                    .max(region.get_velocity_range_start()),
                preset_region
                    .get_velocity_range_end()
                    .min(region.get_velocity_range_end()),
            ];
            if keys[0] > keys[1] || velocities[0] > velocities[1] {
                continue;
            }
            if zones.len() == REGIONS {
                return Err("Soundfont presets may contain at most 256 sample regions".into());
            }
            let header = bank
                .font
                .get_sample_headers()
                .get(region.get_sample_id())
                .ok_or("Invalid SF2 sample reference")?;
            if header.get_sample_type() & 0x8000 != 0
                || !(8000..=384000).contains(&header.get_sample_rate())
            {
                return Err("Unsupported ROM sample or SF2 sample rate".into());
            }
            let start = usize::try_from(region.get_sample_start())
                .map_err(|_| "Invalid SF2 sample start")?;
            let end =
                usize::try_from(region.get_sample_end()).map_err(|_| "Invalid SF2 sample end")?;
            if start >= end || end > bank.font.get_wave_data().len() {
                return Err("SF2 sample range is invalid".into());
            }
            let loop_start = region.get_sample_start_loop().max(0) as usize;
            let loop_end = region.get_sample_end_loop().max(0) as usize;
            let mode = if loop_start < start || loop_end > end || loop_start >= loop_end {
                0
            } else {
                match region.get_sample_modes() {
                    rustysynth::LoopMode::NoLoop => 0,
                    rustysynth::LoopMode::Continuous => 1,
                    rustysynth::LoopMode::LoopUntilNoteOff => 3,
                }
            };
            let root = region.get_root_key();
            if !(0..=127).contains(&root) {
                return Err("SF2 sample requires a valid root key".into());
            }
            let attenuation = f64::from(
                region.get_initial_attenuation() + preset_region.get_initial_attenuation(),
            );
            let tune = 100 * (region.get_coarse_tune() + preset_region.get_coarse_tune())
                + region.get_fine_tune()
                + preset_region.get_fine_tune();
            let scale = region.get_scale_tuning() + preset_region.get_scale_tuning();
            if !(-960.0..=1440.0).contains(&attenuation)
                || !(-12000..=12000).contains(&tune)
                || !(0..=1200).contains(&scale)
            {
                return Err("SF2 attenuation or tuning exceeds native limits".into());
            }
            let stereo = if matches!(header.get_sample_type(), 2 | 4) {
                0.5
            } else {
                1.0
            };
            zones.push(Zone {
                start,
                end,
                loop_start,
                loop_end,
                mode,
                root: f64::from(root),
                tune: f64::from(tune),
                scale: f64::from(scale),
                sample_rate: f64::from(header.get_sample_rate()),
                gain: 10.0f64.powf(-attenuation / 20.0) * stereo,
                keys,
                velocities,
            });
        }
    }
    if zones.is_empty() {
        return Err("Soundfont preset contains no playable sample regions".into());
    }
    let mut choices = vec![[NONE; LAYERS]; 128 * 128].into_boxed_slice();
    for key in 0..128 {
        for velocity in 0..128 {
            let mut count = 0;
            for (index, zone) in zones.iter().enumerate() {
                if (zone.keys[0]..=zone.keys[1]).contains(&key)
                    && (zone.velocities[0]..=zone.velocities[1]).contains(&velocity)
                {
                    if count == LAYERS {
                        return Err(
                            "Soundfont presets may overlap at most four sample regions per note"
                                .into(),
                        );
                    }
                    choices[key as usize * 128 + velocity as usize][count] = index as u16;
                    count += 1;
                }
            }
        }
    }
    let data = Arc::new(Instrument {
        spec: spec.clone(),
        bank,
        zones: zones.into_boxed_slice(),
        choices,
    });
    INSTRUMENTS.with_borrow_mut(|items| {
        items.retain(|(_, data)| data.strong_count() != 0);
        if items.len() < 64 {
            items.push((spec.clone(), Arc::downgrade(&data)));
        }
    });
    Ok(data)
}
