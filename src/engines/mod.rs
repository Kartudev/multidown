//! Dónde están los programas externos.

pub mod install;
pub mod process;

use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Engine {
    YtDlp,
    GalleryDl,
    Ffmpeg,
    Deno,
}

pub const ALL: [Engine; 4] = [Engine::YtDlp, Engine::GalleryDl, Engine::Ffmpeg, Engine::Deno];

impl Engine {
    pub fn name(self) -> &'static str {
        match self {
            Engine::YtDlp => "yt-dlp",
            Engine::GalleryDl => "gallery-dl",
            Engine::Ffmpeg => "ffmpeg",
            Engine::Deno => "deno",
        }
    }

    /// Nombre del ejecutable dentro de la carpeta de cada versión.
    pub fn exe(self) -> &'static str {
        match self {
            Engine::YtDlp if cfg!(windows) => "yt-dlp.exe",
            Engine::YtDlp => "yt-dlp_linux",
            Engine::GalleryDl if cfg!(windows) => "gallery-dl.exe",
            Engine::GalleryDl => "gallery-dl",
            Engine::Ffmpeg if cfg!(windows) => "ffmpeg.exe",
            Engine::Ffmpeg => "ffmpeg",
            Engine::Deno if cfg!(windows) => "deno.exe",
            Engine::Deno => "deno",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Engines {
    root: PathBuf,
}

impl Engines {
    pub fn new(root: PathBuf) -> Self {
        Engines { root }
    }

    pub fn default_root() -> PathBuf {
        dirs::data_local_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("multidown")
            .join("bin")
    }

    pub fn root(&self) -> &std::path::Path {
        &self.root
    }

    /// Versión instalada y completa, según el archivo puntero.
    pub fn version(&self, engine: Engine) -> Option<String> {
        let pointer = self.root.join(engine.name()).join("current");
        let version = std::fs::read_to_string(pointer).ok()?;
        Some(version.trim().to_owned())
    }

    pub fn path(&self, engine: Engine) -> Option<PathBuf> {
        let exe = self.root.join(engine.name()).join(self.version(engine)?).join(engine.exe());
        exe.is_file().then_some(exe)
    }

    pub fn missing(&self) -> Vec<Engine> {
        ALL.into_iter().filter(|e| self.path(*e).is_none()).collect()
    }
}
