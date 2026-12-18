fn main() {
    let manifest =
        tauri_build::AppManifest::new().commands(&["choose_notebook", "read_note", "save_note"]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))
        .expect("failed to build desktop application metadata");
}
