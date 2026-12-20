import { Channel, invoke, isTauri } from "@tauri-apps/api/core";
import { onBeforeUnmount, onUnmounted, shallowRef, watch, type Ref } from "vue";
import type { SideEvent } from "./pen-buttons";
import { HEIGHT, WIDTH } from "./sketch-ink";

type Bounds = { left: number; top: number; right: number; bottom: number };
type Sample = { x: number; y: number; pressure: number | null };
export type PenEvent =
  | (Sample & { phase: "down"; eraser: boolean })
  | (Sample & { phase: "move" })
  | { phase: "outside" }
  | { phase: "up" }
  | { phase: "cancel" };
type Message = (PenEvent | { phase: "disarmed" } | { phase: "reset" } | { phase: "side"; event: SideEvent }) & { generation: number; sequence: number };

let nextGeneration = 0;
const owner = shallowRef<{ panel: HTMLElement }>();
// Panels share one GTK route. A palette can cover paper in either pane.
const palettePauses = shallowRef(0);

export function usesNativePen() {
  return /Linux/.test(navigator.platform) && isTauri();
}

export function useSketchPenOwner(panel: Ref<HTMLElement | null>) {
  if (!usesNativePen()) return;
  watch(panel, (current, _, onCleanup) => {
    if (current) onCleanup(() => {
      if (owner.value?.panel === current) owner.value = undefined;
    });
  }, { flush: "sync" });
  return () => {
    // Opening or focusing a sketch panel selects it. Focus elsewhere does
    // not transfer ownership, including to the other pane's source field.
    if (panel.value) owner.value = { panel: panel.value };
  };
}

export function geometry(svg: SVGSVGElement) {
  const style = window.getComputedStyle(svg);
  if (style.visibility !== "visible" || Number(style.opacity) === 0) return;
  const viewport = window.visualViewport;
  if (viewport && (viewport.scale !== 1 || viewport.offsetLeft || viewport.offsetTop)) return;
  const viewportWidth = viewport?.width ?? window.innerWidth;
  const viewportHeight = viewport?.height ?? window.innerHeight;
  const matrix = svg.getScreenCTM();
  if (!matrix || matrix.b || matrix.c || matrix.a <= 0 || matrix.d <= 0) return;
  // Include only the viewBox itself, excluding borders and letterbox space.
  const rect = svg.getBoundingClientRect();
  const bounds = {
    left: Math.max(0, rect.left, matrix.e),
    top: Math.max(0, rect.top, matrix.f),
    right: Math.min(viewportWidth, rect.right, matrix.e + matrix.a * WIDTH),
    bottom: Math.min(viewportHeight, rect.bottom, matrix.f + matrix.d * HEIGHT),
  };
  for (let ancestor = svg.parentElement; ancestor; ancestor = ancestor.parentElement) {
    const style = window.getComputedStyle(ancestor);
    if (style.visibility !== "visible" || Number(style.opacity) === 0) return;
    const clipX = style.overflowX !== "visible";
    const clipY = style.overflowY !== "visible";
    if (!clipX && !clipY) continue;
    const box = ancestor.getBoundingClientRect();
    if (clipX) {
      bounds.left = Math.max(bounds.left, box.left + ancestor.clientLeft);
      bounds.right = Math.min(bounds.right, box.left + ancestor.clientLeft + ancestor.clientWidth);
    }
    if (clipY) {
      bounds.top = Math.max(bounds.top, box.top + ancestor.clientTop);
      bounds.bottom = Math.min(bounds.bottom, box.top + ancestor.clientTop + ancestor.clientHeight);
    }
  }
  if (!Object.values(bounds).every(Number.isFinite) ||
      bounds.left >= bounds.right || bounds.top >= bounds.bottom) return;
  return {
    bounds, inverse: matrix.inverse(),
    key: [matrix.a, matrix.d, matrix.e, matrix.f, ...Object.values(bounds),
      viewportWidth, viewportHeight, window.devicePixelRatio].join(),
  };
}

export function useSketchPen(
  surface: Ref<SVGSVGElement | null>,
  panel: () => HTMLElement | null,
  enabled: () => boolean,
  receive: (event: PenEvent, inverse: DOMMatrix) => void,
  interrupt: () => void,
  unavailable: () => void,
  side?: {
    mode: () => { mode: "detect" } | { mode: "bound"; source: number; buttons: number[] } | undefined;
    receive: (event: SideEvent) => void;
    reset?: () => void;
  },
) {
  if (!usesNativePen()) return;

  let route: { generation: number; sequence: number; key: string; channel: Channel<Message> } | undefined;
  let frame = 0;
  let failedKey: string | undefined;
  let blurred = false;
  let paused = false;
  let monitoringPause = false;
  let pauseGeneration = 0;

  function pause(watchProximity = false) {
    const watch = watchProximity && route && { generation: route.generation, sequence: route.sequence };
    monitoringPause = !!watch;
    if (monitoringPause) interrupt();
    if (!paused) {
      paused = true;
      palettePauses.value++;
    }
    // Disarm even if a previous route has already been detached locally.
    // The generation also invalidates any older arm still queued in GTK.
    pauseGeneration = ++nextGeneration;
    return invoke<boolean>("set_sketch_pen", { generation: pauseGeneration, ...(watch && { watchProximity: watch }) });
  }

  function resume() {
    if (!paused) return;
    paused = false;
    if (monitoringPause) detach(true);
    monitoringPause = false;
    palettePauses.value--;
  }

  function armedSurface() {
    const svg = surface.value;
    const doc = svg?.ownerDocument;
    if (!palettePauses.value && (side?.mode()?.mode === "detect" || owner.value?.panel === panel()) && enabled() && svg?.isConnected &&
        !blurred && doc?.hasFocus() && !doc.hidden) return svg;
  }

  function detach(disarm: boolean) {
    if (!route) return;
    const { generation, channel } = route;
    route = undefined;
    channel.onmessage = () => {};
    interrupt();
    if (disarm) void invoke("set_sketch_pen", { generation: monitoringPause ? pauseGeneration : generation }).catch(() => {});
  }

  function refresh() {
    const svg = armedSurface();
    const current = svg && geometry(svg);
    const sideMode = side?.mode();
    if (!svg || !current) {
      if (!monitoringPause) detach(!palettePauses.value);
      else if (owner.value?.panel !== panel()) side?.reset?.();
      failedKey = undefined;
      return;
    }
    const key = current.key + JSON.stringify(sideMode ?? null);
    if (route?.key === key || failedKey === key) return;
    // A newer arm supersedes the old geometry. GTK keeps suppression for
    // any owned contact until lift, while the renderer ends its ink now.
    detach(false);
    const generation = ++nextGeneration;
    const channel = new Channel<Message>(event => {
      if (route?.generation !== generation || event.generation !== generation ||
          event.sequence <= route.sequence) return;
      if (event.sequence !== route.sequence + 1 && event.phase !== "reset") {
        if (!sideMode) return;
        failedKey = key;
        detach(true);
        unavailable();
        if (monitoringPause) side?.reset?.();
        return;
      }
      route.sequence = event.sequence;
      if (event.phase === "reset") {
        interrupt();
        side?.reset?.();
        return;
      }
      if (monitoringPause && event.phase === "disarmed") {
        side?.reset?.();
        return;
      }
      if (monitoringPause) {
        if (event.phase === "side" && event.event.phase === "cancel") side?.reset?.();
        return;
      }
      if (event.phase === "disarmed") {
        failedKey = key;
        detach(false);
        return;
      }
      // Layout and clipping can change between frames without a scroll or resize
      // event. Recheck before accepting ink against the armed GTK bounds.
      const live = armedSurface() === svg && geometry(svg);
      if (!live || live.key !== current.key) {
        refresh();
        return;
      }
      if (event.phase === "side") {
        const edge = event.event;
        if ("x" in edge && !svg.contains(svg.ownerDocument.elementFromPoint(edge.x, edge.y))) {
          side?.receive({ phase: "cancel" });
        } else {
          side?.receive(edge);
        }
        return;
      }
      if (event.phase === "down" || event.phase === "move") {
        const { x, y, pressure } = event;
        const { left, top, right, bottom } = live.bounds;
        if (!(x >= left && x < right && y >= top && y < bottom)) return;
        if (!(pressure === null || (pressure >= 0 && pressure <= 1))) return;
        if (!svg.contains(svg.ownerDocument.elementFromPoint(x, y))) {
          side?.receive({ phase: "cancel" });
          if (event.phase === "move") receive({ phase: "outside" }, live.inverse);
          return;
        }
      }
      receive(event, live.inverse);
    });
    route = { generation, sequence: 0, key, channel };
    void invoke("set_sketch_pen", { generation, bounds: current.bounds, channel, ...(sideMode && { sideMode }) }).catch(() => {
      if (route?.generation !== generation) return;
      failedKey = key;
      detach(true);
      unavailable();
      if (monitoringPause) side?.reset?.();
    });
  }

  function tick() {
    frame = 0;
    start();
  }

  function start() {
    // Send the initial bounds as soon as the rendered refs are ready.
    // Animation frames track later layout changes.
    refresh();
    if (!frame && armedSurface()) frame = window.requestAnimationFrame(tick);
  }

  function gainedFocus() {
    blurred = false;
    failedKey = undefined;
    start();
  }

  function lostFocus() {
    blurred = true;
    detach(true);
    side?.reset?.();
  }

  watch([surface, panel, enabled, owner, () => side?.mode()], () => {
    failedKey = undefined;
    start();
  }, { flush: "post" });
  watch(enabled, value => { if (!value) detach(true); }, { flush: "sync" });
  watch(palettePauses, () => start(), { flush: "sync" });
  window.addEventListener("focus", gainedFocus);
  window.addEventListener("blur", lostFocus);
  window.addEventListener("scroll", refresh, true);
  window.addEventListener("resize", refresh);
  window.visualViewport?.addEventListener("resize", refresh);
  window.visualViewport?.addEventListener("scroll", refresh);
  const document = window.document;
  function visibilityChanged() {
    if (document.hidden) lostFocus();
    else {
      gainedFocus();
    }
  }
  document.addEventListener("visibilitychange", visibilityChanged);
  onBeforeUnmount(() => {
    detach(true);
    if (frame) window.cancelAnimationFrame(frame);
    window.removeEventListener("focus", gainedFocus);
    window.removeEventListener("blur", lostFocus);
    window.removeEventListener("scroll", refresh, true);
    window.removeEventListener("resize", refresh);
    window.visualViewport?.removeEventListener("resize", refresh);
    window.visualViewport?.removeEventListener("scroll", refresh);
    document.removeEventListener("visibilitychange", visibilityChanged);
  });
  // Resume only after the palette DOM is gone.
  onUnmounted(resume);

  return { pause, resume };
}
