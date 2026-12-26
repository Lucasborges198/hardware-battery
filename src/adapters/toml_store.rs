use crate::{
    domain::config::AppConfig,
    ports::{ConfigStorePort, PortError, PortErrorKind},
};
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
static NEXT: AtomicU64 = AtomicU64::new(1);
#[derive(Clone, Debug)]
pub struct TomlStore {
    path: PathBuf,
}
impl TomlStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }
    pub fn path(&self) -> &Path {
        &self.path
    }
    pub fn exists(&self) -> bool {
        self.path.is_file()
    }
    #[cfg(windows)]
    pub fn windows_default() -> Result<Self, PortError> {
        Ok(Self::new(crate::adapters::windows::storage::config_path()?))
    }
}
fn err(op: &'static str) -> PortError {
    PortError {
        kind: PortErrorKind::Io,
        operation: op,
        retryable: true,
    }
}
impl ConfigStorePort for TomlStore {
    fn load(&self) -> Result<AppConfig, PortError> {
        let mut f = match fs::File::open(&self.path) {
            Ok(x) => x,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(AppConfig::default()),
            Err(_) => return Err(err("open config")),
        };
        let mut text = String::new();
        f.read_to_string(&mut text)
            .map_err(|_| err("read config"))?;
        let cfg: AppConfig = toml::from_str(&text).map_err(|_| PortError {
            kind: PortErrorKind::InvalidFrame,
            operation: "parse config",
            retryable: false,
        })?;
        if cfg.schema_version > 1 {
            return Err(PortError {
                kind: PortErrorKind::Unsupported,
                operation: "future config schema",
                retryable: false,
            });
        }
        cfg.validate().map_err(|_| err("validate config"))?;
        Ok(cfg)
    }
    fn save(&mut self, cfg: &AppConfig) -> Result<(), PortError> {
        cfg.validate().map_err(|_| err("validate config"))?;
        if self.path.exists() {
            let _ = self.load()?;
        }
        let dir = self.path.parent().ok_or_else(|| err("config parent"))?;
        fs::create_dir_all(dir).map_err(|_| err("create config directory"))?;
        let text = toml::to_string_pretty(cfg).map_err(|_| err("serialize config"))?;
        let mut temp = None;
        for _ in 0..20 {
            let n = NEXT.fetch_add(1, Ordering::Relaxed);
            let p = dir.join(format!(".config-{}-{n}.tmp", std::process::id()));
            match OpenOptions::new().write(true).create_new(true).open(&p) {
                Ok(mut f) => {
                    f.write_all(text.as_bytes())
                        .and_then(|_| f.sync_all())
                        .map_err(|_| err("write config"))?;
                    temp = Some(p);
                    break;
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(_) => return Err(err("create config temp")),
            }
        }
        let tmp = temp.ok_or_else(|| err("create config temp"))?;
        let mut verify = String::new();
        fs::File::open(&tmp)
            .and_then(|mut f| f.read_to_string(&mut verify))
            .map_err(|_| err("verify config"))?;
        let parsed: AppConfig = toml::from_str(&verify).map_err(|_| err("verify config"))?;
        parsed.validate().map_err(|_| err("verify config"))?;
        #[cfg(windows)]
        let promoted = crate::adapters::windows::storage::promote_temp(&tmp, &self.path);
        #[cfg(not(windows))]
        let promoted = fs::rename(&tmp, &self.path).map_err(|_| err("promote config"));
        if promoted.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        promoted
    }
}
