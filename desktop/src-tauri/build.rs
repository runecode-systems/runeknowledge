fn main() {
    let manifest = tauri_build::AppManifest::new().commands(&[
        "choose_notebook",
        "read_note",
        "search_notebook",
        "show_source",
        "save_note",
        "note_backlinks",
        "set_markdown_history_menu",
    ]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))
        .expect("failed to build desktop application metadata");
}
