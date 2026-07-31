mod model;
mod renderer;
mod services;
mod subtitles;

use model::{Cue, Project, RenderFrame};
use tauri::Manager;

#[tauri::command]
fn new_project() -> Project {
    Project::default()
}

#[tauri::command]
fn parse_subtitle_file(path: String) -> Result<Vec<Cue>, String> {
    let contents =
        std::fs::read_to_string(&path).map_err(|error| format!("无法读取字幕文件：{error}"))?;
    let extension = std::path::Path::new(&path)
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("");
    subtitles::parse_subtitle_text(&contents, extension).map_err(|error| error.to_string())
}

#[tauri::command]
fn save_project(path: String, project: Project) -> Result<(), String> {
    let project = model::normalize_project(project);
    let json = serde_json::to_string_pretty(&project)
        .map_err(|error| format!("无法序列化项目：{error}"))?;
    std::fs::write(path, json).map_err(|error| format!("无法保存项目：{error}"))
}

#[tauri::command]
fn load_project(path: String) -> Result<Project, String> {
    let json = std::fs::read_to_string(path).map_err(|error| format!("无法读取项目：{error}"))?;
    let project: Project =
        serde_json::from_str(&json).map_err(|error| format!("项目文件格式无效：{error}"))?;
    Ok(model::normalize_project(project))
}

#[tauri::command]
fn preview_frame(project: Project, timestamp_ms: u64) -> RenderFrame {
    renderer::render_frame(&model::normalize_project(project), timestamp_ms)
}

#[tauri::command]
async fn probe_audio(path: String) -> Result<services::AudioInfo, String> {
    services::probe_audio(path).await
}

#[tauri::command]
async fn transcribe_audio(app: tauri::AppHandle, path: String) -> Result<Vec<Cue>, String> {
    services::transcribe_audio(app, path).await
}

#[tauri::command]
fn model_status(app: tauri::AppHandle) -> Result<services::ModelStatus, String> {
    services::model_status(app)
}

#[tauri::command]
async fn download_model(app: tauri::AppHandle) -> Result<services::ModelStatus, String> {
    services::download_model(app).await
}

#[tauri::command]
async fn export_video(
    app: tauri::AppHandle,
    tasks: tauri::State<'_, services::ExportTasks>,
    project: Project,
) -> Result<String, String> {
    services::export_video(app, tasks, model::normalize_project(project)).await
}

#[tauri::command]
async fn cancel_export(
    tasks: tauri::State<'_, services::ExportTasks>,
    task_id: String,
) -> Result<(), String> {
    services::cancel_export(tasks, task_id).await
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(services::ExportTasks::default())
        .invoke_handler(tauri::generate_handler![
            new_project,
            parse_subtitle_file,
            save_project,
            load_project,
            preview_frame,
            probe_audio,
            transcribe_audio,
            model_status,
            download_model,
            export_video,
            cancel_export
        ])
        .setup(|app| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_title("Lyrics Roller");
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running Lyrics Roller");
}
