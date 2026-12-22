use super::*;

#[derive(Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub(crate) enum SideMode {
    Detect,
    Bound { source: u64, buttons: Vec<u32> },
}

impl SideMode {
    pub(super) fn valid(&self) -> bool {
        match self {
            Self::Detect => true,
            Self::Bound { source, buttons } => {
                *source > 0
                    && matches!(buttons.as_slice(), [_] | [_, _])
                    && (buttons.len() == 1 || buttons[0] != buttons[1])
                    && buttons.iter().all(|b| (2..=32).contains(b))
            }
        }
    }
}

#[derive(Serialize)]
#[serde(tag = "phase", rename_all = "snake_case")]
pub(super) enum SideEvent {
    Down(Edge),
    Up(Edge),
    Move { x: f64, y: f64 },
    AmbiguousContact { x: f64, y: f64 },
    Cancel,
    Unavailable,
}

#[derive(Serialize)]
pub(super) struct Edge {
    source: u64,
    name: String,
    button: u32,
    contact: bool,
    x: f64,
    y: f64,
}

#[derive(Default)]
pub(super) struct SideButtons {
    pub(super) mode: Option<SideMode>,
    held: Vec<u32>,
}

impl SideButtons {
    pub(super) fn clear_held(&mut self) -> bool {
        let had_held = !self.held.is_empty();
        self.held.clear();
        had_held
    }

    fn detecting(&self) -> bool {
        matches!(self.mode, Some(SideMode::Detect))
    }

    pub(super) fn invalidate_on_tip(&self, emulated: bool) -> bool {
        !emulated && self.detecting() && !self.held.is_empty()
    }

    fn cancel_edge(&mut self) -> bool {
        if self.detecting() {
            // Invalidate the observation, but keep routing its genuine lift.
            !self.held.is_empty()
        } else {
            self.clear_held()
        }
    }

    fn accepts(&self, button: u32) -> bool {
        match &self.mode {
            Some(SideMode::Detect) => true,
            Some(SideMode::Bound { buttons, .. }) => buttons.contains(&button),
            None => false,
        }
    }

    fn ambiguous_release(&self, button: Option<u32>, same_source: bool) -> bool {
        if self.held.is_empty() {
            return false;
        }
        match button {
            Some(1) => false,
            Some(button) if same_source => !self.held.contains(&button),
            Some(button) => self.held.contains(&button),
            None => true,
        }
    }
}

struct Source {
    id: u64,
    device: gdk::Device,
    tool: gdk::DeviceTool,
}

thread_local! {
    // Keep only the last observed source. Object identity avoids granting a
    // different (or reconnected) pen access based on an identical name.
    static SOURCE: RefCell<Option<Source>> = const { RefCell::new(None) };
}

fn source_id(device: &gdk::Device, tool: &gdk::DeviceTool) -> u64 {
    SOURCE.with_borrow_mut(|source| {
        if let Some(previous) = source
            && previous.device == *device
            && previous.tool == *tool
        {
            return previous.id;
        }
        let id = source.as_ref().map_or(1, |previous| previous.id + 1);
        *source = Some(Source {
            id,
            device: device.clone(),
            tool: tool.clone(),
        });
        id
    })
}

fn genuine_side_pen(
    source: InputSource,
    tool: DeviceToolType,
    synthetic: bool,
    emulated: bool,
) -> bool {
    source == InputSource::Pen && tool == DeviceToolType::Pen && !synthetic && !emulated
}

impl Route {
    pub(super) fn cancel_side(&mut self) {
        if self.side.cancel_edge() {
            self.send(PenEvent::Side {
                event: SideEvent::Cancel,
            });
        }
    }

    pub(super) fn side_event(&mut self, view: &WebView, event: &gdk::Event) -> Propagation {
        use EventType::{
            ButtonPress, ButtonRelease, DoubleButtonPress, LeaveNotify, MotionNotify,
            TripleButtonPress,
        };
        let kind = event.event_type();
        if self.side.mode.is_none() || self.channel.is_none() {
            return Propagation::Proceed;
        }
        if kind == LeaveNotify {
            self.cancel_side();
            return Propagation::Proceed;
        }
        let reported_button = event.button();
        let button = reported_button.filter(|button| (2..=32).contains(button));
        if button.is_none() && self.side.held.is_empty() {
            return Propagation::Proceed;
        }
        if !matches!(
            kind,
            ButtonPress | ButtonRelease | DoubleButtonPress | TripleButtonPress | MotionNotify
        ) {
            return Propagation::Proceed;
        }

        let pen = event
            .source_device()
            .zip(event.device_tool())
            .filter(|(device, tool)| {
                genuine_side_pen(
                    device.source(),
                    tool.tool_type(),
                    event.is_send_event(),
                    event.is_pointer_emulated(),
                )
            });
        let same_source = pen.as_ref().is_some_and(|(device, tool)| {
            SOURCE.with_borrow(|source| {
                source
                    .as_ref()
                    .is_some_and(|source| source.device == *device && source.tool == *tool)
            })
        });
        if kind == ButtonRelease && self.side.ambiguous_release(reported_button, same_source) {
            self.cancel_side();
            return Propagation::Proceed;
        }
        if button.is_some_and(|button| !self.side.accepts(button)) {
            return Propagation::Proceed;
        }
        let Some((device, tool)) = pen else {
            if kind == ButtonPress {
                self.cancel_side();
            }
            return Propagation::Proceed;
        };
        if !same_source {
            self.cancel_side();
            if self.side.detecting() && !self.side.held.is_empty() {
                return Propagation::Proceed;
            }
        }
        let Some((x, y)) =
            Self::position(view, event, self.zoom).filter(|(x, y)| self.bounds.contains(*x, *y))
        else {
            self.cancel_side();
            return Propagation::Proceed;
        };
        if kind == MotionNotify {
            if !self.side.held.is_empty() {
                self.send(PenEvent::Side {
                    event: SideEvent::Move { x, y },
                });
            }
            return Propagation::Proceed;
        }
        let Some(button) = button else {
            return Propagation::Proceed; // Tip events follow their original route.
        };
        if matches!(kind, DoubleButtonPress | TripleButtonPress) {
            return if self.side.held.contains(&button) {
                Propagation::Stop
            } else {
                Propagation::Proceed
            };
        }
        if kind == ButtonRelease
            && !self.side.held.contains(&button)
            && !(self.side.detecting() && same_source)
        {
            return Propagation::Proceed;
        }
        let source = source_id(&device, &tool);
        if let Some(SideMode::Bound {
            source: expected, ..
        }) = &self.side.mode
            && source != *expected
        {
            self.cancel_side();
            self.send(PenEvent::Side {
                event: SideEvent::Unavailable,
            });
            return Propagation::Proceed;
        }
        let contact = self.contact.as_ref().is_some_and(|contact| {
            !contact.canceled && contact.device == device && contact.tool == tool
        });
        if !contact
            && (self.contact.is_some()
                || event
                    .state()
                    .is_some_and(|state| state.contains(ModifierType::BUTTON1_MASK)))
        {
            if kind == ButtonPress && self.side.detecting() {
                // The tip may have touched down outside the test area. Even
                // without a tracked hold, this press invalidates verification.
                self.send(PenEvent::Side {
                    event: SideEvent::AmbiguousContact { x, y },
                });
                return Propagation::Stop;
            }
            self.cancel_side();
            return Propagation::Proceed;
        }
        let Some(name) = device.name() else {
            self.cancel_side();
            return Propagation::Proceed;
        };
        let edge = Edge {
            source,
            name: name.to_string(),
            button,
            contact,
            x,
            y,
        };
        let side = if kind == ButtonPress {
            if self.side.held.contains(&button) {
                self.cancel_side(); // A repeated down cannot qualify as a new tap.
                return Propagation::Stop;
            }
            self.side.held.push(button);
            SideEvent::Down(edge)
        } else {
            self.side.held.retain(|held| *held != button);
            SideEvent::Up(edge)
        };
        self.send(PenEvent::Side { event: side });
        Propagation::Stop
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn side_buttons_require_genuine_pen_source_and_tool() {
        use DeviceToolType::{Eraser, Pen};
        assert!(genuine_side_pen(InputSource::Pen, Pen, false, false));
        assert!(!genuine_side_pen(InputSource::Pen, Eraser, false, false));
        assert!(!genuine_side_pen(InputSource::Eraser, Pen, false, false));
        assert!(!genuine_side_pen(InputSource::Mouse, Pen, false, false));
        assert!(!genuine_side_pen(
            InputSource::Touchscreen,
            Pen,
            false,
            false
        ));
        assert!(!genuine_side_pen(InputSource::Pen, Pen, true, false));
        assert!(!genuine_side_pen(InputSource::Pen, Pen, false, true));
    }

    #[test]
    fn unverified_or_mismatched_release_of_a_held_button_cancels() {
        let side = SideButtons {
            mode: Some(SideMode::Detect),
            held: vec![3],
        };
        assert!(side.ambiguous_release(Some(3), false));
        assert!(side.ambiguous_release(None, false));
        assert!(side.ambiguous_release(Some(2), true));
        assert!(!side.ambiguous_release(Some(3), true));
        assert!(!side.ambiguous_release(Some(1), false));
        assert!(!side.ambiguous_release(Some(2), false));
    }

    #[test]
    fn tip_transitions_invalidate_detection_but_preserve_the_held_button() {
        let mut side = SideButtons {
            mode: Some(SideMode::Detect),
            held: vec![3],
        };
        assert!(side.invalidate_on_tip(false));
        assert!(!side.invalidate_on_tip(true));
        assert!(side.cancel_edge());
        assert_eq!(side.held, vec![3]);
        assert!(!side.ambiguous_release(Some(3), true));

        side.mode = Some(SideMode::Bound {
            source: 7,
            buttons: vec![3],
        });
        assert!(!side.invalidate_on_tip(false));
        assert_eq!(side.held, vec![3]);
    }

    #[test]
    fn bound_route_only_accepts_registered_buttons() {
        let mut side = SideButtons {
            mode: Some(SideMode::Bound {
                source: 7,
                buttons: vec![3],
            }),
            held: Vec::new(),
        };
        assert!(side.mode.as_ref().unwrap().valid());
        assert!(side.accepts(3));
        assert!(!side.accepts(2));
        side.mode = Some(SideMode::Detect);
        assert!(side.accepts(3) && side.accepts(2));
        side.mode = None;
        assert!(!side.accepts(3) && !side.accepts(2));
    }
}
