use std::{
    fs,
    io::{Read, Write},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::engine::SampleData;

const FILE_BYTES: u64 = 8 * 1024 * 1024;
const BANK_BYTES: usize = 32 * 1024 * 1024;
const META_BYTES: u64 = 256 * 1024;
const SORTS: &[&str] = &[
    "score",
    "downloads_desc",
    "downloads_asc",
    "rating_desc",
    "rating_asc",
    "duration_desc",
    "duration_asc",
    "created_desc",
    "created_asc",
];

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum Query {
    Url {
        url: String,
    },
    Id {
        id: u32,
    },
    Search {
        query: String,
        sort: String,
        filter: String,
        count: usize,
        max: f64,
    },
}
impl Query {
    pub fn count(&self) -> usize {
        match self {
            Self::Search { count, .. } => *count,
            _ => 1,
        }
    }
    pub fn validate(&self) -> Result<(), String> {
        match self {
            Self::Url { url } => {
                public_url(url)?;
            }
            Self::Id { id } if *id == 0 => {
                return Err("Freesound IDs must be positive integers".into());
            }
            Self::Search {
                query,
                sort,
                filter,
                count,
                max,
            } if query.is_empty()
                || query.len() > 256
                || filter.len() > 512
                || !(1..=8).contains(count)
                || !max.is_finite()
                || !(0.01..=10.0).contains(max)
                || !SORTS.contains(&sort.as_str()) =>
            {
                return Err("Freesound requires a bounded query, supported sort, 1-8 sounds, and a maximum of 10 seconds".into());
            }

            _ => {}
        }
        Ok(())
    }
    fn key(&self) -> Result<String, String> {
        self.validate()?;
        Ok(format!(
            "{:x}",
            Sha256::digest(serde_json::to_vec(self).map_err(|e| e.to_string())?)
        ))
    }
    pub fn label(&self) -> String {
        match self {
            Self::Url { url } => url.clone(),
            Self::Id { id } => format!("Freesound #{id}"),
            Self::Search { query, count, .. } => format!("Freesound: {query} ({count} sounds)"),
        }
    }
}

pub fn freesound(input: serde_json::Value, options: serde_json::Value) -> Result<Query, String> {
    use serde_json::{Map, Value};
    let mut fields = match options {
        Value::Object(fields) => fields,
        _ => return Err("Freesound options must be an object".into()),
    };
    let input = match input {
        Value::Object(values) => {
            if !fields.is_empty() {
                return Err("Freesound object options cannot use a second argument".into());
            }
            fields = values;
            Value::String(
                fields
                    .remove("query")
                    .and_then(|v| v.as_str().map(str::to_owned))
                    .ok_or("Freesound requires a query")?,
            )
        }
        other => other,
    };
    if let Some(id) = input.as_u64() {
        if fields.get("count").is_some_and(|v| v.as_u64() != Some(1)) {
            return Err("Freesound ID requests load exactly one sound".into());
        }
        let query = Query::Id {
            id: u32::try_from(id).map_err(|_| "Freesound ID is too large")?,
        };
        query.validate()?;
        return Ok(query);
    }
    let text = input
        .as_str()
        .ok_or("Freesound expects a positive ID, text, options, or raw query")?;
    let mut raw = Map::new();
    if text.starts_with("query=") {
        if text.len() > 1024 {
            return Err("Freesound raw queries may contain at most 1024 bytes".into());
        }
        for (key, value) in url::form_urlencoded::parse(text.as_bytes()) {
            if !["query", "sort", "filter"].contains(&key.as_ref())
                || raw.contains_key(key.as_ref())
            {
                return Err("Freesound raw queries accept only query, sort, and filter once; credentials stay outside scripts".into());
            }
            raw.insert(key.into_owned(), Value::String(value.into_owned()));
        }
    } else {
        raw.insert("query".into(), Value::String(text.into()));
    }
    for name in ["sort", "filter", "count", "max", "single", "filename"] {
        if let Some(value) = fields.remove(name) {
            raw.insert(name.into(), value);
        }
        for name in ["sort", "filter"] {
            if raw.get(name).is_some_and(|v| !v.is_string()) {
                return Err(format!("Freesound {name} must be text"));
            }
        }
    }
    let query = raw
        .get("query")
        .and_then(Value::as_str)
        .ok_or("Freesound requires query text")?
        .to_owned();
    let sort = match raw.get("sort").and_then(Value::as_str).unwrap_or("score") {
        "downloads" => "downloads_desc",
        "rating" => "rating_desc",
        "duration" => "duration_asc",
        "created" => "created_desc",
        other => other,
    }
    .to_owned();
    let mut filter = raw
        .get("filter")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    for name in ["single", "filename"] {
        if raw.get(name).is_some_and(|v| !v.is_boolean()) {
            return Err(format!("Freesound {name} must be boolean"));
        }
    }
    if raw.get("single").and_then(Value::as_bool).unwrap_or(true) && !text.starts_with("query=") {
        filter.push_str(" ac_single_event:true");
    }
    if raw
        .get("filename")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        if query.contains(['"', '\\']) {
            return Err("Filename queries cannot contain quotes or backslashes".into());
        }
        filter.push_str(&format!(" original_filename:\"{query}\""));
    }
    let count = raw
        .get("count")
        .map_or(Some(1), Value::as_u64)
        .ok_or("Freesound count must be an integer")?;
    let max = raw
        .get("max")
        .map_or(Some(0.5), Value::as_f64)
        .ok_or("Freesound max must be numeric")?;
    let result = Query::Search {
        query,
        sort,
        filter: filter.trim().into(),
        count: usize::try_from(count).map_err(|_| "Freesound count is too large")?,
        max,
    };
    result.validate()?;
    Ok(result)
}
fn public_url(text: &str) -> Result<url::Url, String> {
    let url = url::Url::parse(text).map_err(|_| "Invalid remote sample URL")?;
    if text.len() > 4096
        || !(url.scheme() == "https"
            || cfg!(test) && url.scheme() == "http" && url.host_str() == Some("127.0.0.1"))
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query_pairs().any(|(name, _)| {
            [
                "token",
                "api_key",
                "access_token",
                "authorization",
                "key",
                "signature",
            ]
            .contains(&name.to_ascii_lowercase().as_str())
        })
    {
        return Err(
            "Remote samples require a public HTTPS URL without embedded credentials".into(),
        );
    }
    Ok(url)
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, clap::ValueEnum)]
#[serde(rename_all = "kebab-case")]
pub enum License {
    Cc0,
    CcBy,
    CcByNc,
}
impl License {
    pub fn url(self) -> &'static str {
        match self {
            Self::Cc0 => "https://creativecommons.org/publicdomain/zero/1.0/",
            Self::CcBy => "https://creativecommons.org/licenses/by/4.0/",
            Self::CcByNc => "https://creativecommons.org/licenses/by-nc/4.0/",
        }
    }
    fn parse(text: &str) -> Result<Self, String> {
        let url = public_url(&text.replacen("http://", "https://", 1))?;
        if url.host_str() != Some("creativecommons.org") {
            return Err("Unsupported sample license".into());
        }
        match url.path().trim_end_matches('/') {
            "/publicdomain/zero/1.0" => Ok(Self::Cc0),
            "/licenses/by/3.0" | "/licenses/by/4.0" => Ok(Self::CcBy),
            "/licenses/by-nc/3.0" | "/licenses/by-nc/4.0" => Ok(Self::CcByNc),
            _ => Err(
                "Only CC0, CC BY, and explicitly approved CC BY-NC samples are supported".into(),
            ),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Asset {
    pub sound_id: Option<u32>,
    pub digest: String,
    pub source: String,
    pub name: String,
    pub author: String,
    pub license: License,
    pub license_url: String,
    pub transformation: String,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Record {
    pub schema: u8,
    pub query: Query,
    pub assets: Vec<Asset>,
}

#[derive(Clone)]
pub struct Cache {
    root: PathBuf,
}
impl Cache {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }
    pub fn default_path() -> PathBuf {
        std::env::var_os("RIBBER_SAMPLE_CACHE")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                std::env::var_os("HOME")
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from("."))
                    .join(".ribber/sample-cache")
            })
    }
    pub fn default_cache() -> Self {
        Self::new(Self::default_path())
    }
    pub fn lookup(&self, query: &Query) -> Result<Option<(Record, Vec<PathBuf>)>, String> {
        let path = self.root.join(format!("{}.json", query.key()?));
        let metadata = match fs::metadata(&path) {
            Ok(v) => v,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("Cannot read sample cache: {e}")),
        };
        if !metadata.is_file() || metadata.len() > META_BYTES {
            return Err("Invalid sample cache manifest".into());
        }
        let record: Record = serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?)
            .map_err(|e| format!("Invalid sample cache: {e}"))?;
        if record.schema != 1 || record.query != *query || record.assets.len() != query.count() {
            return Err("Sample cache manifest does not match the request".into());
        }
        let directory = fs::canonicalize(self.root.join("assets"))
            .map_err(|e| format!("Cached assets are missing: {e}"))?;
        let mut files = Vec::new();
        for asset in &record.assets {
            let matching_id = match query {
                Query::Url { .. } => asset.sound_id.is_none(),
                Query::Id { id } => asset.sound_id == Some(*id),
                Query::Search { .. } => asset.sound_id.is_some_and(|id| id != 0),
            };
            if asset.digest.len() != 64
                || !matching_id
                || !asset.digest.bytes().all(|v| v.is_ascii_hexdigit())
                || License::parse(&asset.license_url)? != asset.license
                || asset.name.len() > 256
                || asset.author.len() > 256
                || asset.license != License::Cc0 && asset.author.trim().is_empty()
            {
                return Err("Invalid cached sample attribution or identifier".into());
            }
            public_url(&asset.source)?;
            let file = fs::canonicalize(directory.join(format!("{}.wav", asset.digest)))
                .map_err(|e| format!("Cached sample is missing: {e}; fetch it again"))?;
            if file.parent() != Some(directory.as_path()) {
                return Err("Cached sample escapes its asset directory".into());
            }
            let metadata = fs::metadata(&file).map_err(|e| e.to_string())?;
            if !metadata.is_file() || metadata.len() > FILE_BYTES {
                return Err("Invalid cached audio file".into());
            }
            let digest = format!(
                "{:x}",
                Sha256::digest(fs::read(&file).map_err(|e| e.to_string())?)
            );
            if digest != asset.digest {
                return Err("Cached audio integrity check failed; fetch it again".into());
            }
            files.push(file);
        }
        Ok(Some((record, files)))
    }
    fn store(&self, query: Query, items: Vec<(Arc<SampleData>, Asset)>) -> Result<Record, String> {
        fs::create_dir_all(self.root.join("assets"))
            .map_err(|e| format!("Cannot create sample cache: {e}"))?;
        let lock = fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(self.root.join(".cache.lock"))
            .map_err(|e| format!("Cannot lock sample cache: {e}"))?;
        lock.try_lock()
            .map_err(|_| "Sample cache is busy; try again")?;
        let mut used = 0u64;
        for directory in [&self.root, &self.root.join("assets")] {
            let reserve = if directory == &self.root {
                1
            } else {
                items.len()
            };
            for (index, entry) in fs::read_dir(directory)
                .map_err(|e| e.to_string())?
                .enumerate()
            {
                if index + reserve >= 4096 {
                    return Err("Sample cache exceeds its 4096-entry directory limit".into());
                }
                let metadata = entry
                    .map_err(|e| e.to_string())?
                    .metadata()
                    .map_err(|e| e.to_string())?;
                if metadata.is_file() {
                    used = used.saturating_add(metadata.len());
                }
            }
        }
        let incoming = items
            .iter()
            .map(|(data, _)| data.samples.len() as u64 * 4 + 128)
            .sum::<u64>()
            + META_BYTES;
        if used.saturating_add(incoming) > 512 * 1024 * 1024 {
            return Err(
                "Sample cache exceeds 512 MiB; remove unused cache entries before downloading"
                    .into(),
            );
        }
        let mut assets = Vec::new();
        for (data, mut asset) in items {
            let mut temporary = tempfile::NamedTempFile::new_in(self.root.join("assets"))
                .map_err(|e| e.to_string())?;
            {
                let mut writer = hound::WavWriter::new(
                    temporary.as_file_mut(),
                    hound::WavSpec {
                        channels: 1,
                        sample_rate: data.sample_rate,
                        bits_per_sample: 32,
                        sample_format: hound::SampleFormat::Float,
                    },
                )
                .map_err(|e| e.to_string())?;
                for sample in &data.samples {
                    writer.write_sample(*sample).map_err(|e| e.to_string())?;
                }
                writer.finalize().map_err(|e| e.to_string())?;
            }
            asset.digest = format!(
                "{:x}",
                Sha256::digest(fs::read(temporary.path()).map_err(|e| e.to_string())?)
            );
            temporary
                .persist(
                    self.root
                        .join("assets")
                        .join(format!("{}.wav", asset.digest)),
                )
                .map_err(|e| e.to_string())?;
            assets.push(asset);
        }
        let record = Record {
            schema: 1,
            query,
            assets,
        };
        let mut file = tempfile::NamedTempFile::new_in(&self.root).map_err(|e| e.to_string())?;
        file.write_all(&serde_json::to_vec_pretty(&record).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        file.as_file().sync_all().map_err(|e| e.to_string())?;
        file.persist(self.root.join(format!("{}.json", record.query.key()?)))
            .map_err(|e| e.to_string())?;
        Ok(record)
    }
}

#[derive(Clone, Default)]
pub struct Approval {
    pub network: bool,
    pub noncommercial: bool,
    pub license: Option<License>,
    pub author: String,
}

pub struct Fetcher {
    cache: Cache,
    agent: ureq::Agent,
}
impl Fetcher {
    pub fn new(cache: Cache) -> Self {
        Self {
            cache,
            agent: ureq::AgentBuilder::new()
                .timeout(Duration::from_secs(10))
                .redirects(0)
                .build(),
        }
    }
    fn read(
        &self,
        url: &str,
        key: Option<&str>,
        limit: u64,
        cancel: &AtomicBool,
        deadline: Instant,
    ) -> Result<Vec<u8>, String> {
        public_url(url)?;
        if cancel.load(Ordering::Relaxed) {
            return Err("Sample download canceled".into());
        }
        if Instant::now() >= deadline {
            return Err("Sample request exceeded its 30-second deadline".into());
        }
        let mut request = self.agent.get(url).timeout(
            deadline
                .saturating_duration_since(Instant::now())
                .min(Duration::from_secs(10)),
        );
        if let Some(key) = key {
            request = request.set("Authorization", &format!("Token {key}"));
        }
        let response = request.call().map_err(|e| match e {
            ureq::Error::Status(401 | 403, _) => {
                "Remote access denied; check approval and the Freesound API key".into()
            }
            ureq::Error::Status(429, _) => "Remote service rate limit exceeded; retry later".into(),
            ureq::Error::Status(code, _) => format!("Remote service returned HTTP {code}"),
            _ => "Remote sample service is unavailable or timed out".into(),
        })?;
        if !(200..300).contains(&response.status()) {
            return Err(format!(
                "Remote service returned HTTP {}; redirects are not supported",
                response.status()
            ));
        }
        let mut reader = response.into_reader();
        let mut bytes = Vec::new();
        let mut chunk = [0u8; 16384];
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err("Sample download canceled".into());
            }
            if Instant::now() >= deadline {
                return Err("Sample request exceeded its 30-second deadline".into());
            }
            let count = reader
                .read(&mut chunk)
                .map_err(|_| "Cannot read remote sample response")?;
            if count == 0 {
                break;
            }
            if bytes.len() as u64 + count as u64 > limit {
                return Err("Remote sample response exceeds its size limit".into());
            }
            bytes.extend_from_slice(&chunk[..count]);
        }
        Ok(bytes)
    }
    pub fn fetch(
        &self,
        query: &Query,
        approval: &Approval,
        cancel: &AtomicBool,
        mut progress: impl FnMut(String),
    ) -> Result<(Record, Vec<Arc<SampleData>>), String> {
        query.validate()?;
        if approval.author.len() > 256 {
            return Err("Sample author may contain at most 256 bytes".into());
        }
        let cached = self.cache.lookup(query);
        if !approval.network
            && let Err(error) = &cached
        {
            return Err(error.clone());
        }
        if let Ok(Some((record, paths))) = cached {
            progress("Using licensed offline cache".into());
            let data = paths
                .iter()
                .map(|path| crate::sampler::load_sample(path))
                .collect::<Result<_, _>>()?;
            return Ok((record, data));
        }
        if !approval.network {
            return Err("Network sample access denied; explicit approval is required".into());
        }
        let deadline = Instant::now() + Duration::from_secs(30);
        progress(format!("Resolving {}", query.label()));
        let candidates = match query {
            Query::Url { url } => {
                let license = approval
                    .license
                    .ok_or("URL downloads require an explicit sample license")?;
                if license != License::Cc0 && approval.author.trim().is_empty() {
                    return Err("Attribution licenses require the sample author".into());
                }
                vec![(
                    url.clone(),
                    Asset {
                        sound_id: None,
                        digest: String::new(),
                        source: url.clone(),
                        name: "URL sample".into(),
                        author: approval.author.clone(),
                        license,
                        license_url: license.url().into(),
                        transformation: "Decoded and downmixed to mono float32 WAV".into(),
                    },
                )]
            }
            _ => {
                let key=std::env::var("FREESOUND_API_KEY").map_err(|_|"Set FREESOUND_API_KEY outside scripts before downloading Freesound samples")?;
                let mut url = match query {
                    Query::Id { id } => {
                        url::Url::parse(&format!("https://freesound.org/apiv2/sounds/{id}/"))
                            .unwrap()
                    }
                    _ => url::Url::parse("https://freesound.org/apiv2/search/").unwrap(),
                };
                url.query_pairs_mut()
                    .append_pair("fields", "id,name,username,license,previews,duration,url");
                if let Query::Search {
                    query,
                    sort,
                    filter,
                    count,
                    max,
                } = query
                {
                    let licensing = if approval.noncommercial {
                        ""
                    } else {
                        " AND license:(\"Creative Commons 0\" OR \"Attribution\")"
                    };
                    let custom = if filter.is_empty() {
                        String::new()
                    } else {
                        format!("({filter}) AND ")
                    };
                    url.query_pairs_mut()
                        .append_pair("query", query)
                        .append_pair("sort", sort)
                        .append_pair(
                            "filter",
                            &format!("{custom}duration:[0 TO {max}]{licensing}"),
                        )
                        .append_pair("page_size", &count.to_string())
                        .append_pair("page", "1");
                }
                let value: serde_json::Value = serde_json::from_slice(&self.read(
                    url.as_str(),
                    Some(&key),
                    META_BYTES,
                    cancel,
                    deadline,
                )?)
                .map_err(|_| "Invalid Freesound response")?;
                let values = if matches!(query, Query::Id { .. }) {
                    vec![value]
                } else {
                    value
                        .get("results")
                        .and_then(|v| v.as_array())
                        .ok_or("Freesound returned no results")?
                        .clone()
                };
                if values.len() != query.count() {
                    return Err(
                        "Freesound returned fewer sounds than requested; reduce count".into(),
                    );
                }
                let mut candidates = Vec::new();
                for value in values {
                    let candidate = sound_metadata(&value)?;
                    if let Query::Id { id } = query
                        && candidate.1.sound_id != Some(*id)
                    {
                        return Err("Freesound returned a different sound ID".into());
                    }
                    candidates.push(candidate);
                }
                candidates
            }
        };
        let mut items = Vec::new();
        let mut total = 0;
        for (index, (url, asset)) in candidates.into_iter().enumerate() {
            if asset.name.len() > 256
                || asset.author.len() > 256
                || asset.license != License::Cc0 && asset.author.trim().is_empty()
            {
                return Err("Remote sample attribution is missing or too long".into());
            }
            public_url(&asset.source)?;
            if asset.license == License::CcByNc && !approval.noncommercial {
                return Err("CC BY-NC samples require explicit noncommercial approval".into());
            }
            progress(format!(
                "Downloading sample {}/{}",
                index + 1,
                query.count()
            ));
            let bytes = self.read(&url, None, FILE_BYTES, cancel, deadline)?;
            let data = Arc::new(decode(bytes)?);
            if let Query::Search { max, .. } = query
                && data.samples.len() as f64 / f64::from(data.sample_rate) > *max + 0.1
            {
                return Err("Downloaded sample exceeds the requested duration".into());
            }
            total += data.samples.len() * size_of::<f32>();
            if total > BANK_BYTES {
                return Err("Remote sample banks may decode at most 32 MiB".into());
            }
            items.push((data, asset));
        }
        if cancel.load(Ordering::Relaxed) {
            return Err("Sample download canceled".into());
        }
        let data = items.iter().map(|(data, _)| data.clone()).collect();
        let record = self.cache.store(query.clone(), items)?;
        progress(format!("Cached {} licensed samples", record.assets.len()));
        Ok((record, data))
    }
}

fn sound_metadata(value: &serde_json::Value) -> Result<(String, Asset), String> {
    let text = |key| {
        value
            .get(key)
            .and_then(|v| v.as_str())
            .ok_or("Incomplete Freesound metadata")
    };
    let license_url = text("license")?.to_owned();
    let license = License::parse(&license_url)?;
    let preview = value
        .get("previews")
        .and_then(|v| {
            v.get("preview-hq-mp3")
                .and_then(|v| v.as_str())
                .or_else(|| v.get("preview-hq-ogg").and_then(|v| v.as_str()))
        })
        .ok_or("Freesound preview unavailable")?
        .to_owned();
    let host = public_url(&preview)?.host_str().unwrap().to_owned();
    if host != "cdn.freesound.org" && host != "freesound.org" {
        return Err("Unsupported Freesound preview host".into());
    }
    Ok((
        preview,
        Asset {
            sound_id: Some(
                value
                    .get("id")
                    .and_then(|v| v.as_u64())
                    .and_then(|id| u32::try_from(id).ok())
                    .filter(|id| *id != 0)
                    .ok_or("Invalid Freesound sound ID")?,
            ),
            digest: String::new(),
            source: text("url")?.into(),
            name: text("name")?.into(),
            author: text("username")?.into(),
            license,
            license_url,
            transformation: "Preview decoded and downmixed to mono float32 WAV".into(),
        },
    ))
}

fn decode(bytes: Vec<u8>) -> Result<SampleData, String> {
    use symphonia::core::{
        audio::SampleBuffer, codecs::DecoderOptions, formats::FormatOptions, io::MediaSourceStream,
        meta::MetadataOptions, probe::Hint,
    };
    let stream = MediaSourceStream::new(Box::new(std::io::Cursor::new(bytes)), Default::default());
    let mut format = symphonia::default::get_probe()
        .format(
            &Hint::new(),
            stream,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|_| "Unsupported audio; use WAV, MP3, Ogg Vorbis, or FLAC")?
        .format;
    let track = format
        .default_track()
        .ok_or("Remote audio has no playable track")?;
    let id = track.id;
    let rate = track
        .codec_params
        .sample_rate
        .ok_or("Remote audio has no sample rate")?;
    if !(8000..=384000).contains(&rate) {
        return Err("Remote audio sample rate must be 8000-384000 Hz".into());
    }
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|_| "Unsupported remote audio codec")?;
    let mut samples = Vec::new();
    loop {
        let packet = match format.next_packet() {
            Ok(packet) => packet,
            Err(symphonia::core::errors::Error::IoError(e))
                if e.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                break;
            }
            Err(_) => return Err("Invalid remote audio stream".into()),
        };
        if packet.track_id() != id {
            continue;
        }
        let audio = decoder
            .decode(&packet)
            .map_err(|_| "Cannot decode remote audio")?;
        let channels = audio.spec().channels.count();
        if !(1..=2).contains(&channels) || audio.spec().rate != rate {
            return Err("Remote audio requires one or two channels and a fixed sample rate".into());
        }
        if samples.len() + audio.frames() > rate as usize * 10
            || audio.capacity() > rate as usize * 10
            || (samples.len() + audio.frames()) * size_of::<f32>() > FILE_BYTES as usize - 128
        {
            return Err("Remote audio exceeds the 10-second or 8 MiB decoded file limit".into());
        }
        let mut buffer = SampleBuffer::<f32>::new(audio.capacity() as u64, *audio.spec());
        buffer.copy_interleaved_ref(audio);
        for frame in buffer.samples().chunks_exact(channels) {
            let value = frame.iter().map(|v| f64::from(*v)).sum::<f64>() / channels as f64;
            if !value.is_finite() {
                return Err("Remote audio contains non-finite samples".into());
            }
            samples.push(value as f32);
        }
    }
    if samples.len() < 2 {
        return Err("Remote audio is empty".into());
    }
    Ok(SampleData {
        sample_rate: rate,
        samples: samples.into_boxed_slice(),
    })
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub id: usize,
    pub ticket: u64,
    pub query: Query,
}

type Loaded = Result<(Request, Vec<Arc<SampleData>>), String>;
enum DownloadEvent {
    Progress(String),
    Finished(Loaded),
}

#[derive(Default)]
pub struct Downloads {
    pub pending: Vec<Request>,
    pub active: Option<(Request, Arc<AtomicBool>)>,
    receiver: Option<std::sync::mpsc::Receiver<DownloadEvent>>,
    pub progress: String,
}
impl Downloads {
    pub fn enqueue(&mut self, request: Request) -> Result<(), String> {
        if self.pending.len() + usize::from(self.active.is_some()) >= 4 {
            return Err("At most four remote sample requests may be pending".into());
        }
        self.pending.push(request);
        Ok(())
    }
    pub fn start(&mut self, approval: Approval) {
        if self.active.is_some() || self.pending.is_empty() {
            return;
        }
        let request = self.pending.remove(0);
        let cancel = Arc::new(AtomicBool::new(false));
        self.active = Some((request.clone(), cancel.clone()));
        let (sender, receiver) = std::sync::mpsc::sync_channel(8);
        self.receiver = Some(receiver);
        std::thread::spawn(move || {
            let mut result = Fetcher::new(Cache::default_cache())
                .fetch(&request.query, &approval, &cancel, |text| {
                    let _ = sender.try_send(DownloadEvent::Progress(text));
                })
                .map(|(_, data)| (request, data));
            if cancel.load(Ordering::Relaxed) {
                result = Err("Sample download canceled".into());
            }
            let _ = sender.send(DownloadEvent::Finished(result));
        });
    }
    pub fn poll(&mut self) -> Option<Loaded> {
        while let Some(receiver) = &self.receiver {
            match receiver.try_recv() {
                Ok(DownloadEvent::Progress(text)) => self.progress = text,
                Ok(DownloadEvent::Finished(result)) => {
                    let canceled = self
                        .active
                        .as_ref()
                        .is_some_and(|(_, flag)| flag.load(Ordering::Relaxed));
                    self.active = None;
                    self.receiver = None;
                    return Some(if canceled {
                        Err("Sample download canceled".into())
                    } else {
                        result
                    });
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => return None,
                Err(_) => {
                    self.active = None;
                    self.receiver = None;
                    return Some(Err("Sample downloader stopped unexpectedly".into()));
                }
            }
        }
        None
    }
    pub fn cancel(&mut self) {
        if let Some((_, cancel)) = &self.active {
            cancel.store(true, Ordering::Relaxed);
        }
        self.pending.clear();
        self.progress = "Canceling; no downloaded audio will be attached.".into();
    }
}

impl Drop for Downloads {
    fn drop(&mut self) {
        self.cancel();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::{net::TcpListener, thread};

    fn server(status: u16, body: Vec<u8>) -> (String, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let mut request = [0u8; 4096];
            let _ = stream.read(&mut request).unwrap();
            let header = format!(
                "HTTP/1.1 {status} OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            stream.write_all(header.as_bytes()).unwrap();
            let _ = stream.write_all(&body);
        });
        (format!("http://{address}/sound.wav"), handle)
    }

    fn wav(values: &[f32]) -> Vec<u8> {
        let mut bytes = std::io::Cursor::new(Vec::new());
        let mut writer = hound::WavWriter::new(
            &mut bytes,
            hound::WavSpec {
                channels: 1,
                sample_rate: 8000,
                bits_per_sample: 32,
                sample_format: hound::SampleFormat::Float,
            },
        )
        .unwrap();
        for value in values {
            writer.write_sample(*value).unwrap();
        }
        writer.finalize().unwrap();
        bytes.into_inner()
    }

    #[test]
    fn forms_normalize_and_reject_unbounded_or_authenticated_queries() {
        let query = freesound(
            json!({"query":"atari -loop","sort":"downloads","count":5,"max":2,"single":false}),
            json!({}),
        )
        .unwrap();
        assert!(
            matches!(query,Query::Search{count:5,max:2.0,ref sort,ref filter,..} if sort=="downloads_desc"&&filter.is_empty())
        );
        assert_eq!(
            freesound(json!(4048), json!({})).unwrap(),
            Query::Id { id: 4048 }
        );
        let query = freesound(
            json!("query=kick&sort=rating_desc&filter=duration:[0 TO .25]"),
            json!({"count":2}),
        )
        .unwrap();
        assert!(
            matches!(query,Query::Search{count:2,ref filter,..} if filter=="duration:[0 TO .25]")
        );
        for input in [
            json!(0),
            json!(-1),
            json!(1.5),
            json!({"query":"kick","count":50}),
            json!({"query":"kick","count":1.5}),
            json!({"query":"kick","max":11}),
            json!({"query":"kick","sort":5}),
            json!("query=kick&token=secret"),
            json!("query=kick&query=snare"),
        ] {
            assert!(freesound(input.clone(), json!({})).is_err(), "{input}");
        }
        for url in [
            "http://example.com/audio.wav",
            "https://name:password@example.com/a.wav",
            "https://example.com/a.wav?api_key=secret",
        ] {
            assert!(Query::Url { url: url.into() }.validate().is_err());
        }
    }

    #[test]
    fn url_download_publishes_licensed_cache_and_replays_without_network() {
        let directory = tempfile::tempdir().unwrap();
        let cache = Cache::new(directory.path().join("cache"));
        let samples = vec![0.25; 64];
        let (url, handle) = server(200, wav(&samples));
        let query = Query::Url { url };
        let fetcher = Fetcher::new(cache.clone());
        let approval = Approval {
            network: true,
            license: Some(License::CcBy),
            author: "Test creator".into(),
            ..Approval::default()
        };
        let (record, data) = fetcher
            .fetch(&query, &approval, &AtomicBool::new(false), |_| {})
            .unwrap();
        handle.join().unwrap();
        assert_eq!(data[0].samples.as_ref(), samples);
        assert_eq!(record.assets[0].author, "Test creator");
        assert_eq!(record.assets[0].license, License::CcBy);
        assert!(record.assets[0].transformation.contains("mono"));
        let (offline, decoded) = fetcher
            .fetch(
                &query,
                &Approval::default(),
                &AtomicBool::new(false),
                |_| {},
            )
            .unwrap();
        assert_eq!(offline.assets[0].digest, record.assets[0].digest);
        assert_eq!(decoded[0].samples.as_ref(), samples);
        let lock = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(cache.root.join(".cache.lock"))
            .unwrap();
        lock.try_lock().unwrap();
        assert!(
            cache
                .store(
                    query.clone(),
                    vec![(data[0].clone(), record.assets[0].clone())]
                )
                .unwrap_err()
                .contains("busy")
        );
        drop(lock);
        let (_, paths) = cache.lookup(&query).unwrap().unwrap();
        fs::write(&paths[0], b"corrupt").unwrap();
        assert!(cache.lookup(&query).unwrap_err().contains("integrity"));
        fs::remove_file(&paths[0]).unwrap();
        assert!(cache.lookup(&query).unwrap_err().contains("missing"));
    }

    #[test]
    fn consent_licenses_and_cancel_fail_without_creating_cache() {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().join("cache");
        let fetcher = Fetcher::new(Cache::new(root.clone()));
        let query = Query::Url {
            url: "https://example.invalid/sound.wav".into(),
        };
        assert!(
            fetcher
                .fetch(
                    &query,
                    &Approval::default(),
                    &AtomicBool::new(false),
                    |_| {}
                )
                .unwrap_err()
                .contains("approval")
        );
        let mut approval = Approval {
            network: true,
            ..Approval::default()
        };
        assert!(
            fetcher
                .fetch(&query, &approval, &AtomicBool::new(false), |_| {})
                .unwrap_err()
                .contains("license")
        );
        approval.license = Some(License::CcBy);
        assert!(
            fetcher
                .fetch(&query, &approval, &AtomicBool::new(false), |_| {})
                .unwrap_err()
                .contains("author")
        );
        approval.author = "Test creator".into();
        approval.license = Some(License::CcByNc);
        assert!(
            fetcher
                .fetch(&query, &approval, &AtomicBool::new(false), |_| {})
                .unwrap_err()
                .contains("noncommercial")
        );
        approval.noncommercial = true;
        assert!(
            fetcher
                .fetch(&query, &approval, &AtomicBool::new(true), |_| {})
                .unwrap_err()
                .contains("canceled")
        );
        assert!(!root.exists());
        assert_eq!(
            License::parse("http://creativecommons.org/licenses/by/3.0/").unwrap(),
            License::CcBy
        );
        assert!(License::parse("https://creativecommons.org/licenses/by-sa/4.0/").is_err());
    }

    #[test]
    fn service_errors_size_limits_and_deadlines_are_explicit() {
        let directory = tempfile::tempdir().unwrap();
        let fetcher = Fetcher::new(Cache::new(directory.path().into()));
        for (status, message) in [
            (401, "denied"),
            (403, "denied"),
            (429, "rate limit"),
            (503, "HTTP 503"),
            (302, "HTTP 302"),
        ] {
            let (url, handle) = server(status, b"private response".to_vec());
            let error = fetcher
                .read(
                    &url,
                    None,
                    1024,
                    &AtomicBool::new(false),
                    Instant::now() + Duration::from_secs(2),
                )
                .unwrap_err();
            handle.join().unwrap();
            assert!(error.contains(message), "{error}");
            assert!(!error.contains("private response"));
        }
        let (url, handle) = server(200, vec![0; 4096]);
        assert!(
            fetcher
                .read(
                    &url,
                    None,
                    1024,
                    &AtomicBool::new(false),
                    Instant::now() + Duration::from_secs(2)
                )
                .unwrap_err()
                .contains("size limit")
        );
        handle.join().unwrap();
        assert!(
            fetcher
                .read(
                    "https://example.invalid/a",
                    None,
                    1024,
                    &AtomicBool::new(false),
                    Instant::now() - Duration::from_secs(1)
                )
                .unwrap_err()
                .contains("deadline")
        );
    }

    #[test]
    fn decoding_rejects_invalid_nonfinite_and_overlong_audio() {
        assert!(decode(vec![1, 2, 3]).is_err());
        assert!(
            decode(wav(&[f32::NAN, 0.0]))
                .unwrap_err()
                .contains("non-finite")
        );
        assert!(
            decode(wav(&vec![0.0; 80001]))
                .unwrap_err()
                .contains("10-second")
        );
        assert!(decode(wav(&[])).is_err());
    }

    #[test]
    fn cancellation_retains_the_single_active_slot_until_completion() {
        let mut downloads = Downloads::default();
        let request = Request {
            id: 0,
            ticket: 1,
            query: Query::Id { id: 4048 },
        };
        for _ in 0..4 {
            downloads.enqueue(request.clone()).unwrap();
        }
        assert!(downloads.enqueue(request.clone()).is_err());
        downloads.start(Approval::default());
        let flag = downloads.active.as_ref().unwrap().1.clone();
        downloads.cancel();
        assert!(flag.load(Ordering::Relaxed));
        assert!(downloads.active.is_some() && downloads.pending.is_empty());
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            if let Some(result) = downloads.poll() {
                assert!(result.is_err());
                break;
            }
            assert!(Instant::now() < deadline);
            thread::sleep(Duration::from_millis(2));
        }
        assert!(downloads.active.is_none());
    }

    #[test]
    fn metadata_preserves_attribution_and_uses_available_preview_codecs() {
        let mut value = json!({"id":42,"name":"Test sound","username":"Test creator","license":License::CcBy.url(),
            "url":"https://freesound.org/people/example/sounds/42/","previews":{"preview-hq-mp3":null,"preview-hq-ogg":"https://cdn.freesound.org/previews/test.ogg"}});
        let (preview, asset) = sound_metadata(&value).unwrap();
        assert!(preview.ends_with(".ogg"));
        assert_eq!(asset.sound_id, Some(42));
        assert_eq!(asset.author, "Test creator");
        assert_eq!(asset.license, License::CcBy);
        value["license"] = json!("https://creativecommons.org/licenses/by-sa/4.0/");
        assert!(sound_metadata(&value).unwrap_err().contains("Only CC0"));
        value["license"] = json!(License::Cc0.url());
        value["previews"] = json!({});
        assert!(sound_metadata(&value).unwrap_err().contains("unavailable"));
    }

    #[test]
    fn cancellation_also_rejects_an_already_queued_completion() {
        let request = Request {
            id: 0,
            ticket: 1,
            query: Query::Id { id: 4048 },
        };
        let (sender, receiver) = std::sync::mpsc::channel();
        sender
            .send(DownloadEvent::Finished(Ok((request.clone(), Vec::new()))))
            .unwrap();
        let mut downloads = Downloads {
            active: Some((request, Arc::new(AtomicBool::new(false)))),
            receiver: Some(receiver),
            pending: Vec::new(),
            progress: String::new(),
        };
        downloads.cancel();
        assert!(downloads.poll().unwrap().unwrap_err().contains("canceled"));
    }
}
