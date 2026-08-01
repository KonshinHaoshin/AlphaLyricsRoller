use crate::{
    model::{Cue, ExportBackground, ExportFormat, Project},
    renderer, subtitles,
};
use anyhow::{bail, Context, Result};
use futures_util::StreamExt;
use serde::Serialize;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
    time::Instant,
};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
    process::{Child, Command},
    sync::Mutex,
};
use uuid::Uuid;

const DEFAULT_MODEL_NAME: &str = "ggml-large-v3-turbo-q5_0.bin";
const DEFAULT_MODEL_URL: &str =
    "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q5_0.bin";

pub struct ExportTasks(pub Arc<Mutex<HashMap<String, Arc<Mutex<Child>>>>>);

impl Default for ExportTasks {
    fn default() -> Self {
        Self(Arc::new(Mutex::new(HashMap::new())))
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioInfo {
    pub duration_ms: u64,
    pub path: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelStatus {
    pub installed: bool,
    pub path: String,
    pub name: String,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct TaskEvent {
    pub task_id: String,
    pub status: String,
    pub message: String,
    pub progress: u8,
    pub output_path: Option<String>,
}

pub fn app_data_dir(app: &AppHandle) -> Result<PathBuf> {
    let dir = app
        .path()
        .app_data_dir()
        .context("无法定位应用数据目录。")?;
    std::fs::create_dir_all(&dir).context("无法创建应用数据目录。")?;
    Ok(dir)
}

pub fn model_path(app: &AppHandle) -> Result<PathBuf> {
    let dir = app_data_dir(app)?.join("models");
    std::fs::create_dir_all(&dir)?;
    Ok(dir.join(DEFAULT_MODEL_NAME))
}

pub async fn probe_audio(path: String) -> Result<AudioInfo, String> {
    let binary = find_binary("ffprobe").map_err(display_error)?;
    let output = Command::new(binary)
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
            &path,
        ])
        .output()
        .await
        .map_err(|error| format!("无法运行 ffprobe：{error}"))?;
    if !output.status.success() {
        return Err("FFprobe 无法读取此音频。请确认文件未损坏，或在设置中配置 FFmpeg。".into());
    }
    let seconds: f64 = String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse()
        .map_err(|_| "FFprobe 未返回有效的音频时长。".to_string())?;
    Ok(AudioInfo {
        duration_ms: (seconds * 1000.0).round() as u64,
        path,
    })
}

pub async fn transcribe_audio(app: AppHandle, path: String) -> Result<Vec<Cue>, String> {
    let model = model_path(&app).map_err(display_error)?;
    if !model.exists() {
        return Err("尚未安装本地 Whisper 模型。请先点击“下载模型”。".into());
    }
    let whisper = find_binary("whisper-cli").map_err(|_| {
        "找不到 whisper-cli。请安装或配置 whisper.cpp（可用 LYRICS_ROLLER_WHISPER_CLI 指定路径）。"
            .to_string()
    })?;
    let output_dir = app_data_dir(&app)
        .map_err(display_error)?
        .join("transcriptions");
    tokio::fs::create_dir_all(&output_dir)
        .await
        .map_err(display_error)?;
    let prefix = output_dir.join(Uuid::new_v4().to_string());
    let status = Command::new(whisper)
        .arg("-m")
        .arg(model)
        .arg("-f")
        .arg(&path)
        .arg("-osrt")
        .arg("-of")
        .arg(&prefix)
        .status()
        .await
        .map_err(|error| format!("无法启动 Whisper：{error}"))?;
    if !status.success() {
        return Err("Whisper 转写失败。请确认音频格式可读，且模型完整。".into());
    }
    let srt_path = prefix.with_extension("srt");
    let srt = tokio::fs::read_to_string(&srt_path)
        .await
        .map_err(|_| "Whisper 未生成 SRT 结果。请检查 whisper-cli 版本。".to_string())?;
    subtitles::parse_srt(&srt).map_err(display_error)
}

pub async fn download_model(app: AppHandle) -> Result<ModelStatus, String> {
    let destination = model_path(&app).map_err(display_error)?;
    if destination.exists() {
        return Ok(ModelStatus {
            installed: true,
            path: destination.display().to_string(),
            name: DEFAULT_MODEL_NAME.into(),
        });
    }
    let partial = destination.with_extension("partial");
    let response = reqwest::get(DEFAULT_MODEL_URL)
        .await
        .map_err(|error| format!("模型下载无法开始：{error}"))?
        .error_for_status()
        .map_err(|error| format!("模型下载失败：{error}"))?;
    let expected = response.content_length().unwrap_or(0);
    let mut stream = response.bytes_stream();
    let mut file = tokio::fs::File::create(&partial)
        .await
        .map_err(display_error)?;
    let mut received = 0u64;
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|error| format!("模型下载中断：{error}"))?;
        file.write_all(&chunk).await.map_err(display_error)?;
        received += chunk.len() as u64;
        let progress = if expected == 0 {
            0
        } else {
            ((received * 100) / expected).min(99) as u8
        };
        let _ = app.emit("model-download-progress", progress);
    }
    file.flush().await.map_err(display_error)?;
    tokio::fs::rename(&partial, &destination)
        .await
        .map_err(display_error)?;
    let _ = app.emit("model-download-progress", 100u8);
    Ok(ModelStatus {
        installed: true,
        path: destination.display().to_string(),
        name: DEFAULT_MODEL_NAME.into(),
    })
}

pub fn model_status(app: AppHandle) -> Result<ModelStatus, String> {
    let path = model_path(&app).map_err(display_error)?;
    Ok(ModelStatus {
        installed: path.exists(),
        path: path.display().to_string(),
        name: DEFAULT_MODEL_NAME.into(),
    })
}

pub async fn export_video(
    app: AppHandle,
    tasks: State<'_, ExportTasks>,
    project: Project,
) -> Result<String, String> {
    let output = project
        .export_settings
        .output_path
        .clone()
        .ok_or_else(|| "请选择导出文件位置。".to_string())?;
    let output_path = PathBuf::from(&output);
    let expected_extension = match project.export_settings.format {
        ExportFormat::Mov => "mov",
        ExportFormat::Webm => "webm",
    };
    if output_path
        .extension()
        .and_then(|value| value.to_str())
        .map(|value| value.to_ascii_lowercase())
        != Some(expected_extension.into())
    {
        return Err(format!("导出格式要求 .{expected_extension} 扩展名。"));
    }
    let ffmpeg = find_binary("ffmpeg").map_err(|_| {
        "找不到 FFmpeg。请安装带 libass、ProRes 和 VP9 的 FFmpeg（可用 LYRICS_ROLLER_FFMPEG 指定路径）。"
            .to_string()
    })?;
    ensure_ass_filter(&ffmpeg).await?;
    let use_videotoolbox = matches!(project.export_settings.format, ExportFormat::Mov)
        && has_encoder(&ffmpeg, "prores_videotoolbox").await;
    let task_id = Uuid::new_v4().to_string();
    let temp_dir = app_data_dir(&app).map_err(display_error)?.join("exports");
    tokio::fs::create_dir_all(&temp_dir)
        .await
        .map_err(display_error)?;
    let ass_path = temp_dir.join(format!("{task_id}.ass"));
    tokio::fs::write(&ass_path, renderer::generate_ass(&project))
        .await
        .map_err(display_error)?;

    let duration = project.canvas.duration_ms as f64 / 1000.0;
    let background_color = export_background_color(
        project.export_settings.background,
        &project.export_settings.background_color,
    );
    let color_input = format!(
        "color=c={background_color}:s={}x{}:r={}:d={duration},format=rgba",
        project.canvas.width, project.canvas.height, project.canvas.frame_rate
    );
    let mut command = Command::new(ffmpeg);
    command
        .arg("-y")
        .arg("-f")
        .arg("lavfi")
        .arg("-i")
        .arg(color_input);
    let include_audio = project.export_settings.include_audio && project.audio_path.is_some();
    if include_audio {
        command.arg("-i").arg(project.audio_path.as_ref().unwrap());
    }
    let ass_file = escape_filter_path(&ass_path);
    let filter_pixel_format = if matches!(project.export_settings.format, ExportFormat::Webm) {
        "yuva420p"
    } else {
        "rgba"
    };
    let mut filter =
        format!("[0:v]ass=filename='{ass_file}':alpha=1,format={filter_pixel_format}[v]");
    if let Some(font_path) = &project.lyric_style.font_path {
        if let Some(parent) = Path::new(font_path).parent() {
            filter = format!(
                "[0:v]ass=filename='{ass_file}':fontsdir='{}':alpha=1,format={filter_pixel_format}[v]",
                escape_filter_path(parent)
            );
        }
    }
    command
        .arg("-filter_complex")
        .arg(filter)
        .arg("-map")
        .arg("[v]");
    if include_audio {
        command.arg("-map").arg("1:a?").arg("-shortest");
    }
    match project.export_settings.format {
        ExportFormat::Mov => {
            if use_videotoolbox {
                command.args([
                    "-c:v",
                    "prores_videotoolbox",
                    "-profile:v",
                    "4444",
                    "-pix_fmt",
                    "yuva444p10le",
                    "-allow_sw",
                    "1",
                ]);
            } else {
                command.args([
                    "-c:v",
                    "prores_ks",
                    "-profile:v",
                    "4",
                    "-pix_fmt",
                    "yuva444p10le",
                ]);
            }
            if include_audio {
                command.args(["-c:a", "pcm_s16le"]);
            }
        }
        ExportFormat::Webm => {
            command.args([
                "-c:v",
                "libvpx-vp9",
                "-pix_fmt",
                "yuva420p",
                "-auto-alt-ref",
                "0",
                "-row-mt",
                "1",
                "-cpu-used",
                "4",
                "-deadline",
                "good",
                "-threads",
                "0",
                "-b:v",
                "0",
                "-crf",
                "20",
            ]);
            command.args(["-metadata:s:v:0", "alpha_mode=1"]);
            if include_audio {
                command.args(["-c:a", "libopus", "-b:a", "192k"]);
            }
        }
    }
    command
        .arg("-progress")
        .arg("pipe:1")
        .arg("-nostats")
        .arg(&output)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut process = command
        .spawn()
        .map_err(|error| format!("无法启动 FFmpeg 导出：{error}"))?;
    let progress_stdout = process.stdout.take();
    let child = Arc::new(Mutex::new(process));
    tasks.0.lock().await.insert(task_id.clone(), child.clone());
    let format = project.export_settings.format;
    let encoder_label = if matches!(format, ExportFormat::Mov) && use_videotoolbox {
        "Apple 硬件编码"
    } else if matches!(format, ExportFormat::Webm) {
        "VP9 快速编码"
    } else {
        "软件编码"
    };
    emit_task(
        &app,
        &task_id,
        "running",
        &format!(
            "正在导出 {}（{}）…",
            export_format_label(format),
            encoder_label
        ),
        5,
        None,
    );

    let state = tasks.0.clone();
    let app_for_task = app.clone();
    let id_for_task = task_id.clone();
    let duration_us = project.canvas.duration_ms.saturating_mul(1_000);
    tauri::async_runtime::spawn(async move {
        let mut last_emit = Instant::now();
        let mut out_time_us = 0u64;
        let mut speed = 0.0f64;
        if let Some(stdout) = progress_stdout {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if let Some(value) = line.strip_prefix("out_time_us=") {
                    out_time_us = value.parse::<u64>().unwrap_or(out_time_us);
                } else if let Some(value) = line.strip_prefix("speed=") {
                    speed = value.trim_end_matches('x').parse::<f64>().unwrap_or(speed);
                }
                if line == "progress=end"
                    || (last_emit.elapsed().as_millis() >= 350 && out_time_us > 0)
                {
                    let progress = export_progress(out_time_us, duration_us);
                    emit_export_progress(
                        &app_for_task,
                        &id_for_task,
                        format,
                        progress,
                        out_time_us,
                        duration_us,
                        speed,
                    );
                    last_emit = Instant::now();
                }
                if line == "progress=end" {
                    break;
                }
            }
        }
        let status = child.lock().await.wait().await;
        let event = match status {
            Ok(status) if status.success() => TaskEvent {
                task_id: id_for_task.clone(),
                status: "complete".into(),
                message: "透明视频已导出。".into(),
                progress: 100,
                output_path: Some(output),
            },
            Ok(_) => TaskEvent {
                task_id: id_for_task.clone(),
                status: "error".into(),
                message: "FFmpeg 导出失败。请检查输出位置、字体和可用磁盘空间。".into(),
                progress: 0,
                output_path: None,
            },
            Err(error) => TaskEvent {
                task_id: id_for_task.clone(),
                status: "error".into(),
                message: format!("导出进程异常：{error}"),
                progress: 0,
                output_path: None,
            },
        };
        let _ = app_for_task.emit("export-progress", event);
        state.lock().await.remove(&id_for_task);
        let _ = tokio::fs::remove_file(ass_path).await;
    });
    Ok(task_id)
}

pub async fn cancel_export(tasks: State<'_, ExportTasks>, task_id: String) -> Result<(), String> {
    let child = tasks
        .0
        .lock()
        .await
        .get(&task_id)
        .cloned()
        .ok_or_else(|| "该导出任务已结束或不存在。".to_string())?;
    let result = child
        .lock()
        .await
        .kill()
        .await
        .map_err(|error| format!("无法取消导出：{error}"));
    result
}

fn export_format_label(format: ExportFormat) -> &'static str {
    match format {
        ExportFormat::Mov => "MOV",
        ExportFormat::Webm => "WebM",
    }
}

fn export_background_color(background: ExportBackground, custom_color: &str) -> String {
    match background {
        ExportBackground::Transparent => "black@0.0".into(),
        ExportBackground::Black => "black@1.0".into(),
        ExportBackground::Green => "0x00FF00@1.0".into(),
        ExportBackground::Custom => {
            let clean = custom_color.trim().trim_start_matches('#');
            let valid = clean.len() == 6 && clean.bytes().all(|byte| byte.is_ascii_hexdigit());
            format!("0x{}@1.0", if valid { clean } else { "000000" })
        }
    }
}

async fn has_encoder(ffmpeg: &Path, encoder: &str) -> bool {
    let output = Command::new(ffmpeg)
        .args(["-hide_banner", "-encoders"])
        .output()
        .await;
    let Ok(output) = output else {
        return false;
    };
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .any(|line| line.split_whitespace().nth(1) == Some(encoder))
}

fn export_progress(out_time_us: u64, duration_us: u64) -> u8 {
    if duration_us == 0 {
        return 5;
    }
    ((out_time_us as f64 / duration_us as f64) * 100.0)
        .round()
        .clamp(5.0, 99.0) as u8
}

fn format_eta(seconds: f64) -> String {
    let total = seconds.max(0.0).round() as u64;
    if total >= 60 {
        format!("{}分{:02}秒", total / 60, total % 60)
    } else {
        format!("{}秒", total)
    }
}

fn emit_export_progress(
    app: &AppHandle,
    task_id: &str,
    format: ExportFormat,
    progress: u8,
    out_time_us: u64,
    duration_us: u64,
    speed: f64,
) {
    let remaining = if speed > 0.0 && duration_us > out_time_us {
        format_eta((duration_us - out_time_us) as f64 / 1_000_000.0 / speed)
    } else {
        "计算中".into()
    };
    let speed_label = if speed > 0.0 {
        format!(" · {:.1}x", speed)
    } else {
        String::new()
    };
    let _ = app.emit(
        "export-progress",
        TaskEvent {
            task_id: task_id.into(),
            status: "running".into(),
            message: format!(
                "正在导出 {} · 剩余 {}{}",
                export_format_label(format),
                remaining,
                speed_label
            ),
            progress,
            output_path: None,
        },
    );
}

fn emit_task(
    app: &AppHandle,
    task_id: &str,
    status: &str,
    message: &str,
    progress: u8,
    output_path: Option<String>,
) {
    let _ = app.emit(
        "export-progress",
        TaskEvent {
            task_id: task_id.into(),
            status: status.into(),
            message: message.into(),
            progress,
            output_path,
        },
    );
}

fn find_binary(name: &str) -> Result<PathBuf> {
    let env_name = format!(
        "LYRICS_ROLLER_{}",
        name.to_ascii_uppercase().replace('-', "_")
    );
    if let Ok(path) = std::env::var(env_name) {
        if Path::new(&path).exists() {
            return Ok(PathBuf::from(path));
        }
    }
    let candidates = match name {
        "ffmpeg" => vec![
            "/opt/homebrew/opt/ffmpeg-full/bin/ffmpeg",
            "ffmpeg",
            "/opt/homebrew/bin/ffmpeg",
        ],
        "ffprobe" => vec![
            "/opt/homebrew/opt/ffmpeg-full/bin/ffprobe",
            "ffprobe",
            "/opt/homebrew/bin/ffprobe",
        ],
        "whisper-cli" => vec!["whisper-cli", "/opt/homebrew/bin/whisper-cli"],
        _ => vec![name],
    };
    for candidate in candidates {
        if std::process::Command::new(candidate)
            .arg("-version")
            .output()
            .is_ok()
        {
            return Ok(PathBuf::from(candidate));
        }
    }
    bail!("{name} 不可用")
}

async fn ensure_ass_filter(ffmpeg: &Path) -> Result<(), String> {
    let output = Command::new(ffmpeg)
        .args(["-hide_banner", "-filters"])
        .output()
        .await
        .map_err(|error| format!("无法检查 FFmpeg 滤镜：{error}"))?;
    let filters = String::from_utf8_lossy(&output.stdout);
    let has_ass = filters
        .lines()
        .any(|line| line.split_whitespace().nth(1) == Some("ass"));
    if has_ass {
        Ok(())
    } else {
        Err(
            "当前 FFmpeg 没有 libass 的 ass 滤镜，无法渲染滚动字幕。请配置带 libass 的 FFmpeg。"
                .into(),
        )
    }
}

fn escape_filter_path(path: &Path) -> String {
    path.display()
        .to_string()
        .replace('\\', "\\\\")
        .replace(':', "\\:")
        .replace('\'', "\\'")
}

fn display_error(error: impl std::fmt::Display) -> String {
    error.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_background_colors_are_explicit() {
        assert_eq!(
            export_background_color(ExportBackground::Transparent, "#ff00ff"),
            "black@0.0"
        );
        assert_eq!(
            export_background_color(ExportBackground::Black, "#ff00ff"),
            "black@1.0"
        );
        assert_eq!(
            export_background_color(ExportBackground::Green, "#ff00ff"),
            "0x00FF00@1.0"
        );
        assert_eq!(
            export_background_color(ExportBackground::Custom, "#1234ab"),
            "0x1234ab@1.0"
        );
        assert_eq!(
            export_background_color(ExportBackground::Custom, "not-a-color"),
            "0x000000@1.0"
        );
    }
}
