use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkshopKind {
    Preset,
    Wallpaper,
    Equalizer,
}

impl WorkshopKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Preset => "preset",
            Self::Wallpaper => "wallpaper",
            Self::Equalizer => "equalizer",
        }
    }

    pub fn from_str_opt(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "preset" => Some(Self::Preset),
            "wallpaper" => Some(Self::Wallpaper),
            "equalizer" => Some(Self::Equalizer),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WorkshopSort {
    #[default]
    Popular,
    Newest,
    Downloads,
}

impl WorkshopSort {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Popular => "popular",
            Self::Newest => "newest",
            Self::Downloads => "downloads",
        }
    }

    pub fn from_str_or_default(s: Option<&str>) -> Self {
        match s.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
            Some("newest" | "new") => Self::Newest,
            Some("downloads" | "downloaded") => Self::Downloads,
            _ => Self::Popular,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkshopItem {
    pub id: String,
    pub kind: WorkshopKind,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub tags: Vec<String>,
    pub author_id: String,
    pub author_username: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_display_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_avatar_url: Option<String>,
    #[serde(default)]
    pub preview_media_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wallpaper_media_id: Option<String>,
    #[serde(default)]
    pub payload: serde_json::Value,
    #[serde(default)]
    pub downloads_count: u64,
    #[serde(default)]
    pub installed: bool,
    #[serde(default)]
    pub is_owner: bool,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkshopListResponse {
    pub items: Vec<WorkshopItem>,
    pub total: u64,
    pub has_more: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkshopPublishRequest {
    pub kind: WorkshopKind,
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub payload: serde_json::Value,
    #[serde(default)]
    pub preview_data_urls: Vec<String>,
    #[serde(default)]
    pub wallpaper_data_url: Option<String>,
    /// Дополнительные растровые ассеты пресета (`custom_art`, `cursor`, `thumb`).
    #[serde(default)]
    pub extra_media_data_urls: std::collections::HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkshopInstallResponse {
    pub item_id: String,
    pub installed: bool,
    pub downloads_count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkshopReportRequest {
    pub reason: String,
}
