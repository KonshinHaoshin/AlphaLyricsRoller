use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Cue {
    pub id: Uuid,
    pub start_ms: u64,
    pub end_ms: u64,
    pub lines: Vec<String>,
    #[serde(default)]
    pub translation_lines: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Canvas {
    pub width: u32,
    pub height: u32,
    pub frame_rate: u32,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricStyle {
    pub font_family: String,
    pub font_path: Option<String>,
    pub font_size: f32,
    pub active_color: String,
    pub inactive_color: String,
    pub stroke_color: String,
    pub stroke_width: f32,
    pub shadow_color: String,
    pub shadow_offset: f32,
    pub line_gap: f32,
    pub alignment: Alignment,
    pub focus_position: f32,
    pub inactive_opacity: f32,
    pub active_scale: f32,
    pub transition_ms: u64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Alignment {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportSettings {
    pub format: ExportFormat,
    pub include_audio: bool,
    pub output_path: Option<String>,
    #[serde(default)]
    pub background: ExportBackground,
    #[serde(default = "default_export_background_color")]
    pub background_color: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ExportFormat {
    Mov,
    Webm,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ExportBackground {
    Transparent,
    Black,
    Green,
    Custom,
}

impl Default for ExportBackground {
    fn default() -> Self {
        Self::Transparent
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub version: u8,
    pub name: String,
    pub canvas: Canvas,
    pub audio_path: Option<String>,
    pub cues: Vec<Cue>,
    pub lyric_style: LyricStyle,
    pub export_settings: ExportSettings,
    #[serde(default)]
    pub translation_settings: TranslationSettings,
    #[serde(default = "default_preview_background")]
    pub preview_background: String,
    #[serde(default = "default_preview_custom_color")]
    pub preview_custom_color: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranslationSettings {
    pub source_language: String,
    pub target_language: String,
    pub layout: TranslationLayout,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum TranslationLayout {
    Original,
    OriginalTranslation,
    TranslationOriginal,
    Translation,
}

impl Default for TranslationSettings {
    fn default() -> Self {
        Self {
            source_language: "auto".into(),
            target_language: "zh".into(),
            layout: TranslationLayout::OriginalTranslation,
        }
    }
}

fn default_preview_background() -> String {
    "dark".into()
}

fn default_preview_custom_color() -> String {
    "#111827".into()
}

fn default_export_background_color() -> String {
    "#00FF00".into()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderItem {
    pub cue_id: Uuid,
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub opacity: f32,
    pub scale: f32,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderFrame {
    pub timestamp_ms: u64,
    pub active_group_id: Option<Uuid>,
    pub items: Vec<RenderItem>,
}

impl Default for Project {
    fn default() -> Self {
        Self {
            version: 1,
            name: "未命名歌词项目".into(),
            canvas: Canvas {
                width: 1080,
                height: 1920,
                frame_rate: 30,
                duration_ms: 30_000,
            },
            audio_path: None,
            cues: vec![
                Cue {
                    id: Uuid::new_v4(),
                    start_ms: 0,
                    end_ms: 3_200,
                    lines: vec!["导入音频或字幕，开始制作滚动歌词".into()],
                    translation_lines: Vec::new(),
                },
                Cue {
                    id: Uuid::new_v4(),
                    start_ms: 3_600,
                    end_ms: 6_800,
                    lines: vec!["当前句会高亮并自然滚动".into()],
                    translation_lines: Vec::new(),
                },
                Cue {
                    id: Uuid::new_v4(),
                    start_ms: 7_200,
                    end_ms: 10_000,
                    lines: vec!["透明 MOV 与 WebM 随时导出".into()],
                    translation_lines: Vec::new(),
                },
            ],
            lyric_style: LyricStyle {
                font_family: "PingFang SC".into(),
                font_path: None,
                font_size: 58.0,
                active_color: "#FFFFFF".into(),
                inactive_color: "#D0D7E6".into(),
                stroke_color: "#111827".into(),
                stroke_width: 0.0,
                shadow_color: "#00000099".into(),
                shadow_offset: 3.0,
                line_gap: 16.0,
                alignment: Alignment::Center,
                focus_position: 0.42,
                inactive_opacity: 0.55,
                active_scale: 1.14,
                transition_ms: 220,
            },
            export_settings: ExportSettings {
                // VP9 WebM preserves transparency at a fraction of ProRes 4444's size.
                format: ExportFormat::Webm,
                include_audio: true,
                output_path: None,
                background: ExportBackground::Transparent,
                background_color: default_export_background_color(),
            },
            translation_settings: TranslationSettings::default(),
            preview_background: default_preview_background(),
            preview_custom_color: default_preview_custom_color(),
        }
    }
}

pub fn normalize_project(mut project: Project) -> Project {
    project.cues.retain(|cue| {
        cue.end_ms > cue.start_ms && !cue.lines.iter().all(|line| line.trim().is_empty())
    });
    project
        .cues
        .sort_by_key(|cue| (cue.start_ms, cue.end_ms, cue.id));
    project.canvas.width = project.canvas.width.clamp(64, 7680);
    project.canvas.height = project.canvas.height.clamp(64, 7680);
    project.canvas.frame_rate = project.canvas.frame_rate.clamp(1, 120);
    let caption_end = project.cues.iter().map(|cue| cue.end_ms).max().unwrap_or(0);
    project.canvas.duration_ms = project.canvas.duration_ms.max(caption_end).max(1_000);
    project.lyric_style.focus_position = project.lyric_style.focus_position.clamp(0.1, 0.9);
    project.lyric_style.inactive_opacity = project.lyric_style.inactive_opacity.clamp(0.0, 1.0);
    project.lyric_style.active_scale = project.lyric_style.active_scale.clamp(0.5, 2.0);
    if !matches!(
        project.preview_background.as_str(),
        "dark" | "black" | "white" | "checkerboard" | "custom"
    ) {
        project.preview_background = default_preview_background();
    }
    project
}
