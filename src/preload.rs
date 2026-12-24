use std::path::{Path, PathBuf};

#[derive(Default)]
pub struct Preload {
    pub path: PathBuf,
    pub source: Option<String>,
    pub asking: bool,
    pub approved: bool,
}

impl Preload {
    pub fn restore(path: PathBuf) -> Result<Self, String> {
        let source = crate::editor::read_script(&path)?;
        Ok(Self {
            path,
            source: Some(source),
            asking: true,
            approved: false,
        })
    }
    pub fn save(&mut self, path: &Path, source: &str) -> Result<(), String> {
        if source.len() > 64 * 1024 {
            return Err("Preload scripts must be at most 64 KiB".into());
        }
        crate::editor::save_script(path, source)?;
        self.path = path.to_path_buf();
        if self.asking || self.approved {
            self.source = Some(source.to_owned());
            self.asking = true;
        }
        self.approved = false;
        Ok(())
    }
    pub fn load(&self) -> Result<String, String> {
        crate::editor::read_script(&self.path)
    }
    pub fn take_approved(&mut self) -> Option<(String, PathBuf)> {
        if !self.approved {
            return None;
        }
        self.approved = false;
        self.source.take().map(|source| {
            (
                source,
                self.path.parent().unwrap_or(Path::new(".")).to_path_buf(),
            )
        })
    }
}
