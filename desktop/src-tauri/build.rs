fn main() {
    let manifest = tauri_build::AppManifest::new().commands(&[
        "choose_notebook",
        "read_note",
        "search_notebook",
        "show_source",
        "save_note",
        "note_backlinks",
        "prepare_new_note",
        "cancel_new_note",
        "create_new_note",
        "update_draft",
        "close_with_drafts",
        "cancel_draft_close",
        "publish_sketch",
        "read_sketch",
        "set_markdown_history_menu",
        "set_sketch_pen",
    ]);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(manifest))
        .expect("failed to build desktop application metadata");
}
