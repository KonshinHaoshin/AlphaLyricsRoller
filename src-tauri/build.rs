fn main() {
    // Some exFAT/removable volumes create AppleDouble resource files (._*) next
    // to capability JSON files. Tauri treats every file in that directory as a
    // permission manifest, so remove only those non-source metadata files.
    if let Ok(entries) = std::fs::read_dir("capabilities") {
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().starts_with("._") {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    tauri_build::build()
}
