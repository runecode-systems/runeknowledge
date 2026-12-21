use std::cell::RefCell;

mod side_buttons;
use side_buttons::{SideButtons, SideEvent, SideMode};

use gtk::{
    gdk::{self, AxisUse, DeviceToolType, EventType, InputSource, ModifierType},
    glib::{self, Propagation, SignalHandlerId},
    prelude::*,
};
use serde::{Deserialize, Serialize};
use tauri::{
    WebviewWindow,
    ipc::{Channel, JavaScriptChannelId},
};
use webkit2gtk::{SettingsExt, WebView, WebViewExt};

#[derive(Clone, Copy, Deserialize)]
pub(crate) struct Bounds {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

impl Bounds {
    fn valid(self) -> bool {
        [self.left, self.top, self.right, self.bottom]
            .into_iter()
            .all(f64::is_finite)
            && self.left >= 0.0
            && self.top >= 0.0
            && self.left < self.right
            && self.top < self.bottom
    }

    fn contains(self, x: f64, y: f64) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }
}

#[derive(Serialize)]
#[serde(tag = "phase", rename_all = "snake_case")]
enum PenEvent {
    Down {
        x: f64,
        y: f64,
        pressure: Option<f64>,
        eraser: bool,
    },
    Move {
        x: f64,
        y: f64,
        pressure: Option<f64>,
    },
    Side {
        event: SideEvent,
    },
    Outside,
    Up,
    Cancel,
    Disarmed,
    Reset,
}

#[derive(Serialize)]
pub(crate) struct Message {
    generation: u64,
    sequence: u64,
    #[serde(flatten)]
    event: PenEvent,
}

struct Contact {
    device: gdk::Device,
    tool: gdk::DeviceTool,
    canceled: bool,
    outside: bool,
}

struct Route {
    generation: u64,
    sequence: u64,
    channel: Option<Channel<Message>>,
    bounds: Bounds,
    zoom: f64,
    widget_size: (i32, i32, i32),
    handlers: Vec<SignalHandlerId>,
    contact: Option<Contact>,
    side: SideButtons,
    paused: bool,
    last_proximity_out: u64,
}

impl Route {
    fn next_message(&mut self, event: PenEvent) -> Message {
        self.sequence += 1;
        Message {
            generation: self.generation,
            sequence: self.sequence,
            event,
        }
    }

    fn send(&mut self, event: PenEvent) -> bool {
        let message = self.next_message(event);
        self.channel
            .as_ref()
            .is_some_and(|channel| channel.send(message).is_ok())
    }

    fn disarm(&mut self) {
        if let Some(contact) = &mut self.contact {
            contact.canceled = true;
        }
        self.side = SideButtons::default();
        if let Some(channel) = self.channel.take() {
            let message = self.next_message(PenEvent::Disarmed);
            defer_channel_close(channel, Some(message));
        }
    }

    fn disconnect(mut self, view: &WebView) {
        self.disarm();
        for handler in self.handlers {
            view.disconnect(handler);
        }
    }

    fn cancel_contact(&mut self) {
        if let Some(contact) = &mut self.contact
            && !contact.canceled
        {
            contact.canceled = true;
            self.cancel_side();
            self.send(PenEvent::Cancel);
        }
    }

    fn proximity_out(&mut self) {
        self.contact = None;
        self.side.clear_held();
        // Deliver one terminal event even if the side button was already lifted.
        if self.channel.is_some() {
            self.last_proximity_out = self.sequence + 1;
            self.send(PenEvent::Reset);
        }
    }

    fn position(view: &WebView, event: &gdk::Event, zoom: f64) -> Option<(f64, f64)> {
        // As in Wry's synthetic mouse path, coordinates in the WebView's own
        // GDK window are logical pixels. Page zoom alone converts them to CSS px.
        let window = event.window()?;
        if !view.has_window() || Some(window) != WidgetExt::window(view) {
            return None;
        }
        let (x, y) = event.coords()?;
        let (x, y) = (x / zoom, y / zoom);
        (x.is_finite() && y.is_finite()).then_some((x, y))
    }

    fn point(view: &WebView, event: &gdk::Event, zoom: f64) -> Option<(f64, f64, Option<f64>)> {
        let (x, y) = Self::position(view, event, zoom)?;
        let pressure = event
            .axis(AxisUse::Pressure)
            .filter(|value| (0.0..=1.0).contains(value));
        Some((x, y, pressure))
    }

    fn event(&mut self, view: &WebView, event: &gdk::Event, geometry_current: bool) -> Propagation {
        let kind = event.event_type();
        use EventType::{
            ButtonPress, ButtonRelease, DoubleButtonPress, MotionNotify, TripleButtonPress,
        };
        match kind {
            ButtonPress | ButtonRelease | DoubleButtonPress | TripleButtonPress
                if event.button() == Some(1) => {}
            MotionNotify
                if event
                    .state()
                    .is_some_and(|state| state.contains(ModifierType::BUTTON1_MASK)) => {}
            _ => return Propagation::Proceed,
        }
        let Some(device) = event.source_device() else {
            return Propagation::Proceed;
        };
        let source = device.source();
        if !matches!(source, InputSource::Pen | InputSource::Eraser) || event.is_send_event() {
            return Propagation::Proceed;
        }
        let Some(tool) = event.device_tool() else {
            return Propagation::Proceed;
        };
        if kind == ButtonPress {
            let eraser = match tool.tool_type() {
                DeviceToolType::Eraser => true,
                DeviceToolType::Pen => source == InputSource::Eraser,
                _ => return Propagation::Proceed,
            };
            if eraser
                && matches!(self.side.mode, Some(SideMode::Detect))
                && event.is_pointer_emulated()
            {
                return Propagation::Proceed;
            }
            if self.side.invalidate_on_tip(event.is_pointer_emulated()) {
                self.cancel_side();
            }
            // A genuine press starts a new contact even if GTK missed the
            // previous lift. Double/triple press companions follow ownership below.
            self.cancel_contact();
            self.contact = None;
            if !geometry_current || self.channel.is_none() {
                return Propagation::Proceed;
            }
            let Some((x, y, pressure)) = Self::point(view, event, self.zoom) else {
                return Propagation::Proceed;
            };
            if !self.bounds.contains(x, y) {
                return Propagation::Proceed;
            }
            if self.send(PenEvent::Down {
                x,
                y,
                pressure,
                eraser,
            }) {
                self.contact = Some(Contact {
                    device,
                    tool,
                    canceled: false,
                    outside: false,
                });
                return Propagation::Stop;
            }
            return Propagation::Proceed;
        }

        if let Some(contact) = &mut self.contact {
            if contact.device != device || contact.tool != tool {
                return Propagation::Proceed;
            }
            if kind == ButtonRelease {
                let canceled = contact.canceled;
                self.contact = None;
                if self.side.invalidate_on_tip(event.is_pointer_emulated()) {
                    self.cancel_side();
                }
                if !canceled {
                    self.send(PenEvent::Up);
                }
            } else if kind == MotionNotify && !contact.canceled {
                let Some((x, y, pressure)) = Self::point(view, event, self.zoom) else {
                    self.cancel_contact();
                    return Propagation::Stop;
                };
                let outside = !self.bounds.contains(x, y);
                let crossed_outside = outside && !contact.outside;
                contact.outside = outside;
                if crossed_outside {
                    self.send(PenEvent::Outside);
                } else if !outside {
                    self.send(PenEvent::Move { x, y, pressure });
                }
            }
            return Propagation::Stop;
        }
        Propagation::Proceed
    }
}

fn widget_size(view: &WebView) -> (i32, i32, i32) {
    (
        view.allocated_width(),
        view.allocated_height(),
        view.scale_factor(),
    )
}

fn page_zoom(view: &WebView) -> f64 {
    if WebViewExt::settings(view).is_some_and(|settings| settings.is_zoom_text_only()) {
        1.0
    } else {
        view.zoom_level()
    }
}

// All widget operations run on the GTK thread. The high-water mark survives
// disarm so a delayed command cannot resurrect a route for the previous pane.
thread_local! {
    static ROUTE: RefCell<(u64, Option<Route>)> = const { RefCell::new((0, None)) };
}

fn defer_channel_close(channel: Channel<Message>, message: Option<Message>) {
    // GTK can emit focus-out and unmap while Wry is destroying its window
    // under a mutable WindowsStore borrow. Both send and the last Channel drop
    // evaluate JavaScript synchronously. Wait for GTK to return to its main loop.
    // If the window is gone, Wry's original window/webview lookup skips eval.
    glib::idle_add_once(move || {
        if let Some(message) = message {
            let _ = channel.send(message);
        }
        drop(channel);
    });
}

fn disconnect(view: &WebView) {
    let route = ROUTE.with_borrow_mut(|(_, slot)| slot.take());
    if let Some(route) = route {
        route.disconnect(view);
    }
}

fn retire(view: &WebView, mut route: Route) {
    if route.contact.is_some() {
        // Retire the renderer route but suppress its owned contact until lift.
        route.disarm();
        ROUTE.with_borrow_mut(|(_, slot)| *slot = Some(route));
    } else {
        route.disconnect(view);
    }
}

fn disarm(view: &WebView) {
    let route = ROUTE.with_borrow_mut(|(_, slot)| slot.take());
    if let Some(route) = route {
        retire(view, route);
    }
}

#[derive(Deserialize)]
pub(crate) struct ProximityWatch {
    generation: u64,
    sequence: u64,
}

#[tauri::command]
pub(crate) async fn set_sketch_pen(
    window: WebviewWindow,
    generation: u64,
    bounds: Option<Bounds>,
    channel: Option<JavaScriptChannelId>,
    side_mode: Option<SideMode>,
    watch_proximity: Option<ProximityWatch>,
) -> Result<bool, &'static str> {
    if window.label() != "main" {
        return Err("invalid_pen_window");
    }
    if bounds.is_some_and(|bounds| !bounds.valid())
        || bounds.is_some() != channel.is_some()
        || side_mode
            .as_ref()
            .is_some_and(|mode| bounds.is_none() || !mode.valid())
    {
        return Err("invalid_pen_route");
    }
    let channel = channel.map(|id| id.channel_on(window.as_ref().clone()));
    let disarming = bounds.is_none();
    let (applied, mut confirmation) = tauri::async_runtime::channel(1);
    window
        .with_webview(move |platform| {
            let view = platform.inner();
            let previous = ROUTE.with_borrow_mut(|(latest, slot)| {
                if generation < *latest || (generation == *latest && bounds.is_some()) {
                    return Err(());
                }
                *latest = generation;
                Ok(slot.take())
            });
            let Ok(previous) = previous else {
                if let Some(channel) = channel {
                    defer_channel_close(channel, None);
                }
                return;
            };
            let (Some(bounds), Some(channel)) = (bounds, channel) else {
                let can_watch = watch_proximity.as_ref().is_some_and(|watch| {
                    previous.as_ref().is_some_and(|route| {
                        route.channel.is_some()
                            && route.generation == watch.generation
                            && route.last_proximity_out <= watch.sequence
                    })
                });
                if let Some(mut previous) = previous {
                    if can_watch {
                        // Keep only terminal notifications and any already owned tip lift.
                        // The side release must follow GTK's normal path.
                        previous.paused = true;
                        previous.side = SideButtons::default();
                        if let Some(contact) = &mut previous.contact {
                            contact.canceled = true;
                        }
                        ROUTE.with_borrow_mut(|(_, slot)| *slot = Some(previous));
                    } else {
                        retire(&view, previous);
                    }
                }
                // IPC can deliver the pause reply before the earlier terminal event.
                let _ = applied.try_send(watch_proximity.is_none() || can_watch);
                return;
            };
            let zoom = page_zoom(&view);
            let mut route = Route {
                generation,
                sequence: 0,
                channel: Some(channel),
                bounds,
                zoom,
                widget_size: widget_size(&view),
                handlers: Vec::new(),
                contact: None,
                side: SideButtons::default(),
                paused: false,
                last_proximity_out: 0,
            };
            if let Some(mut previous) = previous {
                // A geometry update cancels ink, but the same physical lift
                // still belongs to the old contact.
                route.contact = previous.contact.take().map(|mut contact| {
                    contact.canceled = true;
                    contact
                });
                previous.disconnect(&view);
            }
            if !view.is_mapped() || !view.has_focus() || !zoom.is_finite() || zoom <= 0.0 {
                route.disconnect(&view);
                return;
            }
            view.add_events(gdk::EventMask::PROXIMITY_OUT_MASK);
            if side_mode.is_some() {
                view.add_events(
                    gdk::EventMask::POINTER_MOTION_MASK | gdk::EventMask::LEAVE_NOTIFY_MASK,
                );
            }
            route.side.mode = side_mode;
            route.handlers = vec![
                view.connect_event(|view, event| {
                    if event.event_type() == EventType::GrabBroken {
                        disarm(view);
                        return Propagation::Proceed;
                    }
                    let (propagation, retired) = ROUTE.with_borrow_mut(|(_, slot)| {
                        let Some(current) = slot else {
                            return (Propagation::Proceed, None);
                        };
                        let geometry_current = page_zoom(view) == current.zoom
                            && widget_size(view) == current.widget_size;
                        if event.event_type() == EventType::ProximityOut {
                            current.proximity_out();
                        }
                        if !geometry_current {
                            current.cancel_side();
                            current.cancel_contact();
                            // Suppress only an owned contact until the renderer
                            // supplies bounds for the new scale or size.
                        }
                        let side = if geometry_current {
                            current.side_event(view, event)
                        } else {
                            Propagation::Proceed
                        };
                        let propagation = if side == Propagation::Stop {
                            side
                        } else {
                            current.event(view, event, geometry_current && !current.paused)
                        };
                        let retired = if current.channel.is_none() && current.contact.is_none() {
                            slot.take()
                        } else {
                            None
                        };
                        (propagation, retired)
                    });
                    if let Some(retired) = retired {
                        retired.disconnect(view);
                    }
                    propagation
                }),
                view.connect_focus_out_event(|view, _| {
                    disarm(view);
                    Propagation::Proceed
                }),
                view.connect_grab_notify(|view, was_shadowed| {
                    if !was_shadowed {
                        disarm(view);
                    }
                }),
                view.connect_unmap(disconnect),
            ];
            ROUTE.with_borrow_mut(|(_, slot)| *slot = Some(route));
        })
        .map_err(|_| "pen_webview_unavailable")?;
    if disarming {
        // The palette may overlap the paper only after GTK retires the route.
        return confirmation.recv().await.ok_or("pen_disarm_unconfirmed");
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn channel_close_sends_and_drops_only_after_returning_to_the_main_loop() {
        struct DropProbe(Arc<Mutex<Vec<&'static str>>>);

        impl Drop for DropProbe {
            fn drop(&mut self) {
                self.0.lock().unwrap().push("drop");
            }
        }

        let context = glib::MainContext::default();
        let _owner = context.acquire().unwrap();
        for (message, expected) in [
            (
                Some(Message {
                    generation: 1,
                    sequence: 2,
                    event: PenEvent::Disarmed,
                }),
                &["send", "drop"][..],
            ),
            (None, &["drop"][..]),
        ] {
            let events = Arc::new(Mutex::new(Vec::new()));
            let probe = DropProbe(Arc::clone(&events));
            let channel = Channel::new(move |_| {
                probe.0.lock().unwrap().push("send");
                Ok(())
            });
            defer_channel_close(channel, message);
            assert!(events.lock().unwrap().is_empty());

            assert!(context.iteration(false));
            assert_eq!(*events.lock().unwrap(), expected);
        }
    }
}
