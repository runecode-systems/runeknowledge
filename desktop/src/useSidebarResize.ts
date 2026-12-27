import { computed, onMounted, onBeforeUnmount, ref, watch, type Ref } from "vue";

export function useSidebarResize(notebookLayout: Ref<HTMLElement | null>, useKeyboardFocus: () => void) {
  const stacked = ref(false);
  const sidebarDragging = ref(false);
  const sidebarWidth = ref<number | null>(null);
  const sidebarMin = ref(176);
  const sidebarMax = ref(176);
  const sidebarDefault = ref(176);
  const sidebarCurrent = computed(() => sidebarWidth.value ?? sidebarDefault.value);
  let drag: { handle: HTMLElement; pointer: number; x: number; width: number } | null = null;

  function resizeSidebar(width: number) {
    sidebarWidth.value = Math.max(sidebarMin.value, Math.min(sidebarMax.value, Math.round(width)));
  }

  function stopSidebarDrag(event?: PointerEvent) {
    if (!drag || (event && event.pointerId !== drag.pointer)) return;
    const { handle, pointer } = drag;
    drag = null;
    sidebarDragging.value = false;
    if (handle.hasPointerCapture(pointer)) handle.releasePointerCapture(pointer);
  }

  function measureSidebar() {
    stopSidebarDrag();
    const layout = notebookLayout.value;
    stacked.value = window.matchMedia("(max-width: 36rem)").matches;
    if (!layout || stacked.value) return;
    const rem = parseFloat(window.getComputedStyle(layout.ownerDocument.documentElement).fontSize);
    const available = layout.clientWidth;
    sidebarMin.value = Math.ceil(11 * rem);
    sidebarMax.value = Math.max(sidebarMin.value, Math.floor(available - 20 * rem));
    sidebarDefault.value = Math.max(sidebarMin.value, Math.round(available * .27));
    if (sidebarWidth.value !== null) resizeSidebar(sidebarWidth.value);
  }

  watch(notebookLayout, measureSidebar, { flush: "post" });

  function startSidebarDrag(event: PointerEvent) {
    if (stacked.value || drag || !event.isPrimary || event.button !== 0) return;
    const handle = event.currentTarget as HTMLElement;
    handle.setPointerCapture(event.pointerId);
    // Block WebView selection from starting at the separator.
    event.preventDefault();
    drag = { handle, pointer: event.pointerId, x: event.clientX, width: sidebarCurrent.value };
    sidebarDragging.value = true;
  }

  function moveSidebarDrag(event: PointerEvent) {
    if (stacked.value || !drag || event.pointerId !== drag.pointer) return;
    resizeSidebar(drag.width + event.clientX - drag.x);
  }

  function resizeSidebarWithKey(event: KeyboardEvent) {
    if (stacked.value || drag) return;
    const step = sidebarMin.value / 11;
    let width: number;
    switch (event.key) {
      case "ArrowLeft": width = sidebarCurrent.value - step; break;
      case "ArrowRight": width = sidebarCurrent.value + step; break;
      case "Home": width = sidebarMin.value; break;
      case "End": width = sidebarMax.value; break;
      default: return;
    }
    event.preventDefault();
    useKeyboardFocus();
    resizeSidebar(width);
  }

  onMounted(() => {
    window.addEventListener("resize", measureSidebar);
    measureSidebar();
  });

  onBeforeUnmount(() => {
    window.removeEventListener("resize", measureSidebar);
    stopSidebarDrag();
  });

  return {
    sidebarWidth, sidebarDragging, stacked, sidebarMin, sidebarMax, sidebarCurrent,
    startSidebarDrag, moveSidebarDrag, stopSidebarDrag, resizeSidebarWithKey, useKeyboardFocus,
  };
}
