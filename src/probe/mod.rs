//! Tipos del análisis de un enlace y su interpretación.

pub mod error;
pub mod gallery;
pub mod ytdlp;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Media {
    pub title: String,
    pub author: Option<String>,
    pub duration: Option<u32>,
    pub thumbnail: Option<String>,
    pub content: Content,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Content {
    Video { video: Vec<VideoOption>, audio: Vec<AudioEntry> },
    Gallery(Vec<Item>),
}

impl Default for Content {
    fn default() -> Self {
        Content::Gallery(Vec::new())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct VideoOption {
    pub height: u32,
    pub label: String,
    pub bytes: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioOption {
    Mp3(u32),
    M4a,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AudioEntry {
    pub kind: AudioOption,
    pub bytes: Option<u64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// Posición en la publicación, empezando en 1.
    pub index: usize,
    pub kind: ItemKind,
    pub preview: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemKind {
    Image,
    Video,
    Gif,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProbeError {
    NeedsLogin,
    Unsupported,
    Offline,
    Outdated,
    Playlist,
    Engine(String),
}
