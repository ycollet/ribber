mod parser;
mod playback;
mod programs;

use boa_engine::{Context, JsData, JsNativeError, JsString, JsValue, NativeFunction, js_string};
use boa_gc::{Finalize, Trace};
use serde::{Deserialize, Serialize};
use std::{
    cell::RefCell,
    collections::HashMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::Arc,
};

pub(crate) use playback::Voice;
pub const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
pub(crate) const LAYERS: usize = 4;
const REGIONS: usize = 256;
const NONE: u16 = u16::MAX;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(deny_unknown_fields)]
pub struct Spec {
    pub file: PathBuf,
    pub license: PathBuf,
    pub name: String,
    pub source: String,
    pub preset_bank: u16,
    pub program: u8,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Catalog {
    schema: u8,
    banks: Vec<Entry>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    index: u8,
    name: String,
    file: PathBuf,
    license: PathBuf,
    #[serde(default)]
    source: String,
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct Options {
    file: Option<PathBuf>,
    license: Option<PathBuf>,
    source: String,
    bank: u8,
    #[serde(rename = "presetBank")]
    preset_bank: u16,
}

pub(crate) struct Bank {
    font: rustysynth::SoundFont,
    bytes: usize,
}

pub struct Instrument {
    pub spec: Spec,
    bank: Arc<Bank>,
    zones: Box<[Zone]>,
    choices: Box<[[u16; LAYERS]]>,
}
impl std::fmt::Debug for Instrument {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SoundfontInstrument")
            .field("spec", &self.spec)
            .finish_non_exhaustive()
    }
}
impl Instrument {
    pub(crate) fn shares_bank(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.bank, &other.bank)
    }
    pub(crate) fn bank_bytes(&self) -> usize {
        self.bank.bytes
    }
    pub(crate) fn retained_bytes<'a>(instruments: impl Iterator<Item = &'a Self>) -> usize {
        let mut banks = Vec::new();
        let mut bytes = 0;
        for data in instruments {
            if !banks.iter().any(|known: &&Self| known.shares_bank(data)) {
                bytes += data.bank_bytes();
                banks.push(data);
            }
        }
        bytes
    }
}
#[derive(Default)]
pub(crate) struct Budget {
    instruments: Vec<Arc<Instrument>>,
}
impl Budget {
    pub(crate) fn admit(&mut self, data: &Arc<Instrument>) -> Result<(), String> {
        if self
            .instruments
            .iter()
            .any(|other| Arc::ptr_eq(other, data))
        {
            return Ok(());
        }
        let bytes = Instrument::retained_bytes(
            std::iter::once(data.as_ref()).chain(self.instruments.iter().map(Arc::as_ref)),
        );
        if bytes > 128 * 1024 * 1024 || self.instruments.len() >= 16 {
            return Err(
                "Soundfont loading permits 128 MiB and sixteen presets per evaluation".into(),
            );
        }
        self.instruments.push(data.clone());
        Ok(())
    }
}

fn read_bounded(path: &Path, limit: u64, label: &str) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|file| file.take(limit + 1).read_to_end(&mut bytes))
        .map_err(|error| format!("Cannot read {label}: {error}"))?;
    if bytes.len() as u64 > limit {
        return Err(format!("{label} exceeds its size limit"));
    }
    Ok(bytes)
}
#[derive(Clone, Copy)]
struct Zone {
    start: usize,
    end: usize,
    loop_start: usize,
    loop_end: usize,
    mode: u8,
    root: f64,
    tune: f64,
    scale: f64,
    sample_rate: f64,
    gain: f64,
    keys: [i32; 2],
    velocities: [i32; 2],
}

fn local(base: &Path, path: &Path) -> Result<PathBuf, String> {
    if path.as_os_str().is_empty()
        || path.to_string_lossy().len() > 4096
        || path.to_string_lossy().contains("://")
    {
        return Err(
            "Soundfont requires local SF2 and license paths; bank downloads are disabled".into(),
        );
    }
    fs::canonicalize(if path.is_absolute() {
        path.to_path_buf()
    } else {
        base.join(path)
    })
    .map_err(|e| format!("Cannot read sound bank {}: {e}", path.display()))
}

fn entry(base: &Path, options: Options) -> Result<Spec, String> {
    if options.bank > 4 || options.preset_bank > 16383 {
        return Err("Soundfont bank indices are 0-4; presetBank is 0-16383".into());
    }
    let entry = if let Some(file) = options.file {
        if options.bank != 0 {
            return Err("Use either a direct SF2 file or a catalog bank index".into());
        }
        Entry {
            index: 0,
            name: file
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .into(),
            file,
            license: options
                .license
                .ok_or("Direct SF2 files require a local license file")?,
            source: options.source,
        }
    } else {
        let path = base.join("soundfonts.json");
        let metadata = fs::metadata(&path).map_err(|e| {
            format!("Cannot read soundfonts.json: {e}; provide licensed local banks")
        })?;
        if !metadata.is_file() || metadata.len() > 65536 {
            return Err("Soundfont catalogs require a regular JSON file of at most 64 KiB".into());
        }
        let mut catalog: Catalog =
            serde_json::from_slice(&read_bounded(&path, 65536, "soundfont catalog")?)
                .map_err(|e| format!("Invalid soundfont catalog: {e}"))?;
        if catalog.schema != 1 || catalog.banks.is_empty() || catalog.banks.len() > 5 {
            return Err("Soundfont catalogs require schema 1 and one to five banks".into());
        }
        let mut seen = [false; 5];
        for bank in &catalog.banks {
            if bank.index > 4 || seen[bank.index as usize] {
                return Err("Soundfont catalog indices must be unique and from 0 to 4".into());
            }
            seen[bank.index as usize] = true;
        }
        let index = catalog
            .banks
            .iter()
            .position(|bank| bank.index == options.bank)
            .ok_or("Requested soundfont bank is not configured")?;
        catalog.banks.remove(index)
    };
    if entry.name.is_empty() || entry.name.len() > 256 || entry.source.len() > 4096 {
        return Err("Invalid sound bank name or source".into());
    }
    if !entry.source.is_empty() {
        let source = url::Url::parse(&entry.source)
            .map_err(|_| "Sound bank source must be a HTTPS reference")?;
        if source.scheme() != "https"
            || source.host_str().is_none()
            || !source.username().is_empty()
            || source.password().is_some()
        {
            return Err(
                "Sound bank source must be a public HTTPS reference without credentials".into(),
            );
        }
    }
    Ok(Spec {
        file: local(base, &entry.file)?,
        license: local(base, &entry.license)
            .map_err(|error| format!("Cannot read sound bank license: {error}"))?,
        name: entry.name,
        source: entry.source,
        preset_bank: options.preset_bank,
        program: 0,
    })
}

pub fn prepare(spec: &Spec) -> Result<Arc<Instrument>, String> {
    parser::instrument(spec)
}

#[derive(Default)]
struct Loader {
    base: PathBuf,
    prepared: HashMap<Spec, Arc<Instrument>>,
    budget: Budget,
}
#[derive(Trace, Finalize, JsData)]
struct Host {
    #[unsafe_ignore_trace]
    loader: RefCell<Loader>,
}

pub(crate) fn register(context: &mut Context) -> Result<(), String> {
    context.insert_data(Host {
        loader: RefCell::new(Loader {
            base: ".".into(),
            ..Loader::default()
        }),
    });
    context
        .register_global_builtin_callable(
            js_string!("__ribberSoundfont"),
            3,
            NativeFunction::from_fn_ptr(host),
        )
        .map_err(|e| format!("Cannot initialize native sound banks: {e}"))
}

fn host(_: &JsValue, args: &[JsValue], context: &mut Context) -> boa_engine::JsResult<JsValue> {
    let text = |index: usize, context: &mut Context| {
        args.get(index)
            .ok_or_else(|| JsNativeError::typ().with_message("Soundfont arguments are required"))?
            .to_string(context)
            .map(|value| value.to_std_string_escaped())
    };
    let input: serde_json::Value = serde_json::from_str(&text(0, context)?)
        .map_err(|e| JsNativeError::typ().with_message(e.to_string()))?;
    let options: serde_json::Value = serde_json::from_str(&text(1, context)?)
        .map_err(|e| JsNativeError::typ().with_message(e.to_string()))?;
    let configured = options.as_object().is_some_and(|value| !value.is_empty());
    let preset_bank = options
        .get("presetBank")
        .and_then(serde_json::Value::as_u64);
    let options: Options = serde_json::from_value(options)
        .map_err(|e| JsNativeError::typ().with_message(e.to_string()))?;
    let listing = args.get(2).is_some_and(JsValue::to_boolean);
    let mut loader = context
        .get_data::<Host>()
        .expect("soundfont host")
        .loader
        .borrow_mut();
    let result = (|| -> Result<serde_json::Value, String> {
        if listing && input.is_null() && !configured {
            return Ok(serde_json::json!(&programs::NAMES[..]));
        }
        let mut spec = entry(&loader.base, options)?;
        let bank = parser::bank(&spec)?;
        if listing {
            return Ok(serde_json::json!(
                bank.font
                    .get_presets()
                    .iter()
                    .filter(|preset| preset_bank.is_none_or(
                        |bank| i32::try_from(bank).ok() == Some(preset.get_bank_number())
                    ))
                    .map(|preset| serde_json::json!({
                        "name": preset.get_name(),
                        "program": preset.get_patch_number(),
                        "presetBank": preset.get_bank_number()
                    }))
                    .collect::<Vec<_>>()
            ));
        }
        spec.program = if let Some(number) = input.as_u64() {
            u8::try_from(number)
                .ok()
                .filter(|number| *number < 128)
                .ok_or("Soundfont programs must be integers from 0 to 127")?
        } else if let Some(name) = input.as_str() {
            programs::NAMES
                .iter()
                .position(|candidate| candidate.eq_ignore_ascii_case(name))
                .map(|index| index as u8)
                .or_else(|| {
                    bank.font
                        .get_presets()
                        .iter()
                        .find(|preset| {
                            preset.get_bank_number() == i32::from(spec.preset_bank)
                                && preset.get_name().eq_ignore_ascii_case(name)
                        })
                        .and_then(|preset| u8::try_from(preset.get_patch_number()).ok())
                })
                .ok_or("Unknown Soundfont instrument; use Soundfont.list()")?
        } else {
            return Err("Soundfont.load expects an instrument name or program number".into());
        };
        let data = parser::compile(&spec, bank)?;
        loader.budget.admit(&data)?;
        loader.prepared.insert(spec.clone(), data);
        Ok(serde_json::json!(spec))
    })()
    .map_err(|error| JsNativeError::typ().with_message(error))?;
    Ok(JsValue::from(JsString::from(result.to_string())))
}
pub(crate) fn set_base_dir(context: &Context, base: PathBuf) {
    context
        .get_data::<Host>()
        .expect("soundfont host")
        .loader
        .borrow_mut()
        .base = base;
}
pub(crate) fn begin(context: &Context) {
    let mut loader = context
        .get_data::<Host>()
        .expect("soundfont host")
        .loader
        .borrow_mut();
    loader.prepared.clear();
    loader.budget = Budget::default();
}
pub(crate) fn prepared(context: &Context, spec: &Spec) -> Option<Arc<Instrument>> {
    context
        .get_data::<Host>()
        .expect("soundfont host")
        .loader
        .borrow()
        .prepared
        .get(spec)
        .cloned()
}
