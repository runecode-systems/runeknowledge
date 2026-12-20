export const buttonSlots = [0, 1] as const;
export type ButtonSlot = typeof buttonSlots[number];
export type Gesture = "tap" | "hold";
export type InkAction = "none" | "undo" | "temporary-erase" | "toggle-highlighter" | "palette";
type Binding = Record<Gesture, InkAction>;
export function bindingEnabled(binding: Binding) {
  return binding.tap !== "none" || binding.hold !== "none";
}
export type Bindings = [Binding, Binding];
export type InkPosition = { x: number; y: number };

export type SideEdge = InkPosition & {
  phase: "down" | "up";
  source: number;
  name: string;
  button: number;
  contact: boolean;
};
export type SideEvent = SideEdge | (InkPosition & { phase: "move" }) | { phase: "cancel" | "unavailable" };
export type PenMapping = { name: string; buttons: [number, number] };
export type VerifiedPen = PenMapping & { source: number };

export const actions: Record<InkAction, string> = {
  none: "None",
  undo: "Undo",
  "temporary-erase": "Temporary erase",
  "toggle-highlighter": "Toggle Pen / Highlighter",
  palette: "Open tool and color palette",
};

export function defaults(): Bindings {
  return [{ tap: "undo", hold: "temporary-erase" }, { tap: "toggle-highlighter", hold: "palette" }];
}

function validButton(value: unknown): value is number {
  return typeof value === "number" && Number.isInteger(value) && value >= 2 && value <= 32;
}

function validAction(action: unknown, gesture: Gesture): action is InkAction {
  return typeof action === "string" && Object.hasOwn(actions, action)
    && (gesture === "hold" || action !== "temporary-erase");
}

export function readPenPreferences(json: string | null): { mapping: PenMapping; bindings: Bindings } | undefined {
  try {
    const data = JSON.parse(json ?? "null");
    const mapping = data?.mapping;
    const bindings = data?.bindings;
    if (data?.version !== 1 || typeof mapping?.name !== "string" || !mapping.name.trim()
        || !Array.isArray(mapping.buttons) || mapping.buttons.length !== 2
        || !mapping.buttons.every(validButton) || mapping.buttons[0] === mapping.buttons[1]
        || !Array.isArray(bindings) || bindings.length !== 2
        || !bindings.every(binding => validAction(binding?.tap, "tap") && validAction(binding?.hold, "hold"))) return;
    return { mapping, bindings: [bindings[0], bindings[1]] };
  } catch {
    return;
  }
}

// Each slot needs two complete observations of the same reported button.
// Slots are prompted separately so a collapsed driver mapping cannot qualify.
export function detectPenButtons() {
  const observations: SideEdge[] = [];
  let pending: SideEdge | undefined;

  return {
    cancel() { pending = undefined; },
    receive(edge: SideEdge) {
      if (edge.phase === "down") {
        // A second press before release makes the physical slot ambiguous.
        pending = pending ? undefined : edge;
        return;
      }
      const down = pending;
      pending = undefined;
      if (!down || down.source !== edge.source || down.button !== edge.button
          || down.contact !== edge.contact || !validButton(edge.button)) return;
      const first = observations[0];
      const hover = observations.length % 2 === 0;
      if (edge.contact === hover) return;
      const previous = observations.at(-1);
      if (first && (edge.source !== first.source || edge.name !== first.name)) return "source";
      if (!hover && edge.button !== previous?.button) return "contact";
      if (observations.length === 2 && edge.button === first?.button) return "duplicate";
      observations.push(edge);
      if (observations.length === 4 && first) {
        return { source: first.source, name: first.name, buttons: [first.button, edge.button] } satisfies VerifiedPen;
      }
      return observations.length;
    },
  };
}

// The same command handlers can serve the pen, toolbar and keyboard shortcut.
// Temporary erase is a scoped override and never changes the chosen tool.
export type InkActionHandlers = {
  undo: () => void;
  temporaryErase: (active: boolean) => void;
  toggleHighlighter: () => void;
  openPalette: (position: InkPosition) => void;
};

export const holdDelay = 350;

export function createPenButtonController(handlers: InkActionHandlers) {
  type Press = { binding: Binding; timer: ReturnType<typeof setTimeout>; held: boolean; position: InkPosition };
  const presses = new Map<ButtonSlot, Press>();

  function run(action: InkAction, point: InkPosition) {
    switch (action) {
      case "undo": handlers.undo(); break;
      case "toggle-highlighter": handlers.toggleHighlighter(); break;
      case "palette": handlers.openPalette(point); break;
    }
  }

  function hold(press: Press) {
    if (press.held) return;
    clearTimeout(press.timer);
    const wasErasing = erasing();
    press.held = true;
    if (press.binding.hold === "temporary-erase") {
      if (!wasErasing) handlers.temporaryErase(true);
    } else run(press.binding.hold, press.position);
  }

  function erasing() {
    return [...presses.values()].some(press => press.held && press.binding.hold === "temporary-erase");
  }

  return {
    down(slot: ButtonSlot, binding: Binding, position: InkPosition) {
      if (presses.has(slot) || !bindingEnabled(binding)) return;
      const press: Press = {
        binding: { ...binding }, held: false, position,
        timer: setTimeout(() => hold(press), holdDelay),
      };
      presses.set(slot, press);
    },
    move(position: InkPosition) {
      for (const press of presses.values()) press.position = position;
    },
    beforeTip() {
      for (const press of presses.values()) {
        if (press.binding.hold === "temporary-erase") hold(press);
      }
    },
    up(slot: ButtonSlot, position: InkPosition) {
      const press = presses.get(slot);
      if (!press) return;
      clearTimeout(press.timer);
      presses.delete(slot);
      if (!press.held) run(press.binding.tap, position);
      else if (press.binding.hold === "temporary-erase" && !erasing()) handlers.temporaryErase(false);
    },
    cancel() {
      const wasErasing = erasing();
      for (const press of presses.values()) clearTimeout(press.timer);
      presses.clear();
      if (wasErasing) handlers.temporaryErase(false);
    },
  };
}
