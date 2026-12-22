export type Gesture = "tap" | "hold";
export type InkAction = "none" | "undo" | "temporary-erase" | "toggle-highlighter" | "palette";
export type Binding = Record<Gesture, InkAction> & { custom?: Gesture[] };
export function bindingEnabled(binding: Binding) {
  return binding.tap !== "none" || binding.hold !== "none";
}
export type InkPosition = { x: number; y: number };

export type SideEdge = InkPosition & {
  phase: "down" | "up";
  source: number;
  name: string;
  button: number;
  contact: boolean;
};
export type SideEvent = SideEdge | (InkPosition & { phase: "move" | "ambiguous_contact" }) | { phase: "cancel" | "unavailable" };
export type PenMapping = { name: string; buttons: number[] };
export type VerifiedPen = PenMapping & { source: number };

export const actions: Record<InkAction, string> = {
  none: "None",
  undo: "Undo",
  "temporary-erase": "Temporary erase",
  "toggle-highlighter": "Toggle Pen / Highlighter",
  palette: "Open tool and color palette",
};

export function defaults(count = 2): Binding[] {
  const tools: Binding = { tap: "toggle-highlighter", hold: "palette" };
  return count === 1 ? [tools] : [{ tap: "undo", hold: "temporary-erase" }, tools];
}

export type PenPreferences = { mapping: PenMapping & { source?: number }; bindings: Binding[] };

export function bindingsFor(pen: PenMapping & { source?: number }, saved: PenPreferences | undefined) {
  return defaults(pen.buttons.length).map((binding, slot) => {
    const button = pen.buttons[slot];
    if (button === undefined || !saved || saved.mapping.name !== pen.name ||
        (saved.mapping.source !== undefined && saved.mapping.source !== pen.source)) return binding;
    const previous = saved.bindings[saved.mapping.buttons.indexOf(button)];
    if (!previous?.custom?.length) return binding;
    for (const gesture of previous.custom) binding[gesture] = previous[gesture];
    return { ...binding, custom: [...previous.custom] };
  });
}

function validButton(value: unknown): value is number {
  return typeof value === "number" && Number.isInteger(value) && value >= 2 && value <= 32;
}

function validAction(action: unknown, gesture: Gesture): action is InkAction {
  return typeof action === "string" && Object.hasOwn(actions, action)
    && (gesture === "hold" || action !== "temporary-erase");
}

export function readPenPreferences(json: string | null): PenPreferences | undefined {
  try {
    const data = JSON.parse(json ?? "null");
    const version = data?.version;
    const mapping = data?.mapping;
    const bindings = data?.bindings;
    if ((version !== 1 && version !== 2 && version !== 3) || typeof mapping?.name !== "string" || !mapping.name.trim()
        || !Array.isArray(mapping.buttons) || (mapping.buttons.length !== 2 && (version === 1 || mapping.buttons.length !== 1))
        || !mapping.buttons.every(validButton) || mapping.buttons[0] === mapping.buttons[1]
        || !Array.isArray(bindings) || bindings.length !== mapping.buttons.length
        || !bindings.every(binding => validAction(binding?.tap, "tap") && validAction(binding?.hold, "hold"))) return;
    if (version === 3 && !bindings.every(binding => binding.custom === undefined ||
        (Array.isArray(binding.custom) && binding.custom.every((gesture: unknown) =>
          gesture === "tap" || gesture === "hold") && new Set(binding.custom).size === binding.custom.length))) return;
    const original = defaults(mapping.buttons.length);
    return {
      mapping: { name: mapping.name, buttons: mapping.buttons },
      bindings: bindings.map(({ tap, hold, custom }: Binding, index: number) => {
        const binding = { tap, hold };
        const base = original[index];
        const overrides = version === 3 ? custom : (["tap", "hold"] as const)
          .filter(gesture => base && binding[gesture] !== base[gesture]);
        return overrides?.length ? { ...binding, custom: overrides } : binding;
      }),
    };
  } catch {
    return;
  }
}

// Each slot needs two complete observations of the same reported button.
// Slots are prompted separately so a collapsed driver mapping cannot qualify.
export function detectPenButtons() {
  const observations: SideEdge[] = [];
  let pending: SideEdge | undefined;
  const held = new Map<number, SideEdge>();

  return {
    cancel() {
      pending = undefined;
    },
    verified(): VerifiedPen | undefined {
      const [first, , second] = observations;
      if (!first || held.size || (observations.length !== 2 && observations.length !== 4)) return;
      return { source: first.source, name: first.name, buttons: second ? [first.button, second.button] : [first.button] };
    },
    receive(edge: SideEdge, observe = true) {
      if (!validButton(edge.button) || !Number.isSafeInteger(edge.source) || edge.source <= 0 || !edge.name.trim()) return;
      if (edge.phase === "down") {
        pending = observe && !held.size ? edge : undefined;
        if (!held.has(edge.button)) held.set(edge.button, edge);
        return;
      }
      const down = pending;
      pending = undefined;
      const press = held.get(edge.button);
      if (press && (press.source !== edge.source || press.name !== edge.name)) return "source";
      held.delete(edge.button);
      if (!observe) return;
      if (!down || down.button !== edge.button || down.contact !== edge.contact) return;
      const first = observations[0];
      const hover = observations.length % 2 === 0;
      if (edge.contact === hover) return;
      if (first && (edge.source !== first.source || edge.name !== first.name)) return "source";
      if (!hover && edge.button !== observations.at(-1)?.button) return "contact";
      if (observations.length === 2 && edge.button === first?.button) return "duplicate";
      if (observations.length === 4) return;
      return observations.push(edge);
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
  const presses = new Map<number, Press>();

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
    down(button: number, binding: Binding, position: InkPosition) {
      if (presses.has(button) || !bindingEnabled(binding)) return;
      const press: Press = {
        binding: { ...binding }, held: false, position,
        timer: setTimeout(() => hold(press), holdDelay),
      };
      presses.set(button, press);
    },
    move(position: InkPosition) {
      for (const press of presses.values()) press.position = position;
    },
    beforeTip() {
      for (const press of presses.values()) {
        if (press.binding.hold === "temporary-erase") hold(press);
      }
    },
    up(button: number, position: InkPosition) {
      const press = presses.get(button);
      if (!press) return;
      clearTimeout(press.timer);
      presses.delete(button);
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
