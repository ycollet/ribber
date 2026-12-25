use std::{
    fs,
    path::{Path, PathBuf},
};

fn chunk(name: &[u8; 4], data: Vec<u8>) -> Vec<u8> {
    let mut result = name.to_vec();
    result.extend((data.len() as u32).to_le_bytes());
    result.extend(&data);
    if data.len() % 2 == 1 {
        result.push(0);
    }
    result
}
fn list(name: &[u8; 4], chunks: Vec<Vec<u8>>) -> Vec<u8> {
    let mut data = name.to_vec();
    data.extend(chunks.concat());
    chunk(b"LIST", data)
}
fn name(value: &str) -> Vec<u8> {
    let mut bytes = vec![0; 20];
    let length = value.len().min(20);
    bytes[..length].copy_from_slice(&value.as_bytes()[..length]);
    bytes
}
fn preset(value: &str, program: u16, bank: u16, bag: u16) -> Vec<u8> {
    let mut data = name(value);
    for number in [program, bank, bag] {
        data.extend(number.to_le_bytes());
    }
    data.extend([0; 12]);
    data
}
fn generator(id: u16, amount: u16) -> Vec<u8> {
    [id.to_le_bytes(), amount.to_le_bytes()].concat()
}
fn sample(value: &str, start: u32, end: u32, root: u8) -> Vec<u8> {
    let mut data = name(value);
    for number in [start, end, start, end, 8000] {
        data.extend(number.to_le_bytes());
    }
    data.extend([root, 0]);
    data.extend(0u16.to_le_bytes());
    data.extend(1u16.to_le_bytes());
    data
}

pub fn bytes() -> Vec<u8> {
    bank(false, 1)
}

#[allow(dead_code)]
pub fn velocity_bytes(mode: u16) -> Vec<u8> {
    bank(true, mode)
}

fn bank(velocity_split: bool, mode: u16) -> Vec<u8> {
    let mut pcm = Vec::new();
    for amplitude in [8192.0, 16384.0] {
        for frame in 0..64 {
            let value =
                (amplitude * (std::f64::consts::TAU * frame as f64 / 32.0).sin()).round() as i16;
            pcm.extend(value.to_le_bytes());
        }
    }
    pcm.extend([0; 92]);
    let presets = [
        preset("Acoustic Grand Piano", 0, 0, 0),
        preset("Timpani", 47, 0, 1),
        preset("String Ensemble 1", 48, 0, 2),
        preset("Test drums", 0, 128, 3),
        preset("EOP", 0, 0, 4),
    ]
    .concat();
    let preset_bags = (0u16..=4)
        .flat_map(|index| [index.to_le_bytes(), 0u16.to_le_bytes()].concat())
        .collect();
    let preset_generators = [
        generator(41, 0),
        generator(41, 0),
        generator(41, 0),
        generator(41, 0),
        generator(0, 0),
    ]
    .concat();
    let instruments = [
        name("Test instrument"),
        0u16.to_le_bytes().to_vec(),
        name("EOI"),
        2u16.to_le_bytes().to_vec(),
    ]
    .concat();
    let instrument_bags = [0u16, 0, 3, 0, 6, 0]
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect();
    let instrument_generators = [
        generator(if velocity_split { 44 } else { 43 }, 63 << 8),
        generator(54, mode),
        generator(53, 0),
        generator(
            if velocity_split { 44 } else { 43 },
            64 | ((if velocity_split { 126 } else { 127 }) << 8),
        ),
        generator(54, mode),
        generator(53, 1),
        generator(0, 0),
    ]
    .concat();
    let headers = [
        sample("Low sample", 0, 64, 60),
        sample("High sample", 64, 128, 72),
        sample("EOS", 128, 128, 0),
    ]
    .concat();
    let body = [
        list(
            b"INFO",
            vec![
                chunk(b"ifil", vec![2, 0, 1, 0]),
                chunk(b"INAM", b"Synthetic test bank\0".to_vec()),
            ],
        ),
        list(b"sdta", vec![chunk(b"smpl", pcm)]),
        list(
            b"pdta",
            vec![
                chunk(b"phdr", presets),
                chunk(b"pbag", preset_bags),
                chunk(b"pmod", vec![0; 10]),
                chunk(b"pgen", preset_generators),
                chunk(b"inst", instruments),
                chunk(b"ibag", instrument_bags),
                chunk(b"imod", vec![0; 10]),
                chunk(b"igen", instrument_generators),
                chunk(b"shdr", headers),
            ],
        ),
    ]
    .concat();
    let mut data = b"sfbk".to_vec();
    data.extend(body);
    chunk(b"RIFF", data)
}

pub fn create(directory: &Path) -> PathBuf {
    let file = directory.join("test.sf2");
    fs::write(&file, bytes()).unwrap();
    fs::write(
        directory.join("LICENSE.txt"),
        "CC0: these synthetic test samples are dedicated to the public domain.\n",
    )
    .unwrap();
    let banks=(0..5).map(|index|serde_json::json!({"index":index,"name":format!("Test bank {index}"),
        "file":"test.sf2","license":"LICENSE.txt","source":"https://example.invalid/synthetic-bank"})).collect::<Vec<_>>();
    fs::write(
        directory.join("soundfonts.json"),
        serde_json::to_vec(&serde_json::json!({"schema":1,"banks":banks})).unwrap(),
    )
    .unwrap();
    file
}
