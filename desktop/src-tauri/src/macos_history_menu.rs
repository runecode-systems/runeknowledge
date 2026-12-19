//! Temporarily route the default Edit menu's history pair to the Markdown editor.

use std::{io, sync::Mutex};

use serde::{Deserialize, Serialize};
use tauri::{
    AppHandle, Emitter, EventTarget, Manager, WebviewWindow,
    async_runtime::channel,
    menu::{MenuItem, MenuItemKind, Submenu},
};

struct HistoryMenu {
    edit: Submenu<tauri::Wry>,
    original: [MenuItemKind<tauri::Wry>; 2],
    generation: u64,
    history: Option<Availability>,
}

#[derive(Clone, Copy, Deserialize)]
pub(crate) struct Availability {
    undo: bool,
    redo: bool,
}

#[derive(Clone, Serialize)]
struct Action {
    generation: u64,
    redo: bool,
}

fn item_id(generation: u64, redo: bool) -> String {
    let action = if redo { "redo" } else { "undo" };
    format!("rkn-markdown-{generation}-{action}")
}

pub(crate) fn install(app: &AppHandle) -> tauri::Result<()> {
    let unexpected = || io::Error::other("unexpected default macOS Edit menu");
    let items = app.menu().ok_or_else(unexpected)?.items()?;
    let mut edit = None;
    for item in items {
        if let MenuItemKind::Submenu(submenu) = item
            && submenu.text()? == "Edit"
        {
            edit = Some(submenu);
            break;
        }
    }
    let edit = edit.ok_or_else(unexpected)?;
    let items = edit.items()?;
    let [undo, redo, ..] = items.as_slice() else {
        return Err(unexpected().into());
    };
    if !matches!((undo, redo), (MenuItemKind::Predefined(undo), MenuItemKind::Predefined(redo))
        if undo.text()? == "Undo" && redo.text()? == "Redo")
    {
        return Err(unexpected().into());
    }
    app.manage(Mutex::new(HistoryMenu {
        edit,
        original: [undo.clone(), redo.clone()],
        generation: 0,
        history: None,
    }));
    app.on_menu_event(|app, event| {
        let menu = app.state::<Mutex<HistoryMenu>>();
        let menu = menu.lock().unwrap();
        let Some(history) = menu.history else { return };
        for (redo, enabled) in [(false, history.undo), (true, history.redo)] {
            if enabled && event.id().as_ref() == item_id(menu.generation, redo) {
                let _ = app.emit_to(
                    EventTarget::webview_window("main"),
                    "markdown-history-menu",
                    Action {
                        generation: menu.generation,
                        redo,
                    },
                );
                break;
            }
        }
    });
    Ok(())
}

impl HistoryMenu {
    fn update(
        &mut self,
        app: &AppHandle,
        generation: u64,
        history: Option<Availability>,
    ) -> tauri::Result<()> {
        if generation <= self.generation {
            return Ok(());
        }
        self.generation = generation;
        let replacement = if let Some(history) = history {
            // Embed the generation in the native item itself. A queued AppKit
            // event must never be relabeled with a newer textarea's generation.
            let [undo, redo] = [
                MenuItem::with_id(
                    app,
                    item_id(generation, false),
                    "Undo",
                    history.undo,
                    None::<&str>,
                )?,
                MenuItem::with_id(
                    app,
                    item_id(generation, true),
                    "Redo",
                    history.redo,
                    None::<&str>,
                )?,
            ];
            [MenuItemKind::MenuItem(undo), MenuItemKind::MenuItem(redo)]
        } else if self.history.is_some() {
            self.original.clone()
        } else {
            return Ok(());
        };
        // Stage both items before removing the current pair. In pinned muda,
        // removal at a valid position is infallible on the AppKit thread.
        self.edit.insert(&replacement[0], 2)?;
        if let Err(error) = self.edit.insert(&replacement[1], 3) {
            self.edit.remove_at(2)?;
            return Err(error);
        }
        self.edit.remove_at(1)?;
        self.edit.remove_at(0)?;
        self.history = history;
        Ok(())
    }
}

#[tauri::command]
pub(crate) async fn set_markdown_history_menu(
    window: WebviewWindow,
    generation: u64,
    history: Option<Availability>,
) -> Result<(), String> {
    if window.label() != "main" {
        return Err("invalid window".into());
    }
    let app = window.app_handle().clone();
    let (send, mut receive) = channel(1);
    window
        .run_on_main_thread(move || {
            let result = app.try_state::<Mutex<HistoryMenu>>().map_or_else(
                || Err(io::Error::other("Markdown Edit menu unavailable").into()),
                |menu| menu.lock().unwrap().update(&app, generation, history),
            );
            let _ = send.try_send(result);
        })
        .map_err(|error| error.to_string())?;
    receive
        .recv()
        .await
        .ok_or("macOS Edit menu update interrupted")?
        .map_err(|error| error.to_string())
}
