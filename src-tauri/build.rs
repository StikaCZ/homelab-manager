fn main() {
    // Only the desktop app needs Tauri's build step (the web version has no window).
    if std::env::var_os("CARGO_FEATURE_DESKTOP").is_some() {
        tauri_build::build()
    }
}
