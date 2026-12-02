// Touch on the map: one finger pans, two fingers pinch about their midpoint, a tap selects, a
// press selects and opens the menu, two taps in a row act on the spot. Pointer events, with every
// finger tracked by its id. Nothing is redrawn here; `hooks.setView` only moves the world group.

import { pinchView } from "./geom.js";

// why: Node 22's EventTarget keeps a listener added with capture `true` when it is removed with `true`;
// the options object is removed correctly everywhere.
const CAPTURE = { capture: true };

/**
 * Follows a mouse or pen drag that started with `e` on `surface`: `move(ev, start)` for each step
 * once it passed `threshold` px, then `up(ev, moved, ok)` once. `ok` is false when the pointer was
 * cancelled or Esc was pressed, and then nothing the drag was for may be done. `keys` is where
 * the keyboard is heard; Esc is taken before the page's own handler sees it.
 */
export function followDrag(surface, e, { move, up, threshold = 4 }, keys = globalThis) {
  const start = { x: e.clientX, y: e.clientY };
  let moved = false;
  try {
    surface.setPointerCapture?.(e.pointerId);
  } catch {}
  const finish = (ev, ok) => {
    surface.removeEventListener("pointermove", onMove);
    surface.removeEventListener("pointerup", onUp);
    surface.removeEventListener("pointercancel", onUp);
    keys.removeEventListener("keydown", onKey, CAPTURE);
    up?.(ev, moved, ok);
  };
  const onMove = (ev) => {
    if (!moved && Math.hypot(ev.clientX - start.x, ev.clientY - start.y) < threshold) return;
    moved = true;
    move?.(ev, start);
  };
  const onUp = (ev) => finish(ev, ev.type === "pointerup");
  const onKey = (ev) => {
    if (ev.key !== "Escape") return;
    ev.preventDefault();
    ev.stopImmediatePropagation();
    finish(ev, false);
  };
  surface.addEventListener("pointermove", onMove);
  surface.addEventListener("pointerup", onUp);
  surface.addEventListener("pointercancel", onUp);
  keys.addEventListener("keydown", onKey, CAPTURE);
}

const SLOP = 8;
const LONG_MS = 500;
const TAP_MS = 350;
const DOUBLE_MS = 320;
const DOUBLE_PX = 36;

/**
 * Attaches the gestures to `el`. Hooks: `view()` the current view, `setView(v)` apply it live,
 * `limits()` the zoom range, `done()` a gesture ended, `tap(ev)`, `longPress(ev)`, `dismissMenu()` (a drag began after a press), `doubleTap(ev)`, and `takeover(ev)`, which
 * may claim a one-finger drag for something other than a pan (returns whether it did).
 * Returns `{ down(ev), active() }`: the page calls `down` for each touch that starts on the map.
 */
export function attachGestures(el, hooks) {
  const fingers = new Map();
  let mode = "idle";
  let pinch = null;
  let pan = null;
  let timer = 0;
  let lastTap = null;
  let fling = 0;
  let coasting = false;

  const local = (ev) => {
    const b = el.getBoundingClientRect();
    return { x: ev.clientX - b.left, y: ev.clientY - b.top };
  };
  const two = () => [...fingers.values()].slice(0, 2);

  function begin() {
    cancelAnimationFrame(fling);
    const [a, b] = two();
    if (fingers.size >= 2) {
      mode = "pinch";
      pinch = { view: hooks.view(), a0: { ...a.at }, b0: { ...b.at } };
    } else if (fingers.size === 1) {
      mode = "pending";
      pan = { last: { ...a.at }, speed: { x: 0, y: 0, t: performance.now() } };
    }
  }

  function down(ev) {
    clearTimeout(timer);
    // why: a touch that lands on a coasting map only stops it; it is not a tap on what is under it.
    const caught = coasting && fingers.size === 0;
    coasting = false;
    fingers.set(ev.pointerId, { id: ev.pointerId, ev0: ev, at: local(ev), start: local(ev), t0: performance.now(), moved: false, pressed: false, caught });
    begin();
    if (fingers.size === 1) {
      const finger = fingers.get(ev.pointerId);
      timer = setTimeout(() => {
        if (mode !== "pending" || finger.moved) return;
        finger.pressed = true;
        hooks.longPress(ev);
      }, LONG_MS);
    }
  }

  function move(ev) {
    const finger = fingers.get(ev.pointerId);
    if (!finger) return;
    finger.at = local(ev);
    finger.last = ev;
    if (mode === "pinch") {
      const [a, b] = two();
      hooks.setView(pinchView(pinch.view, pinch.a0, pinch.b0, a.at, b.at, hooks.limits()));
      return;
    }
    if (mode === "pending" && Math.hypot(finger.at.x - finger.start.x, finger.at.y - finger.start.y) > SLOP) {
      finger.moved = true;
      clearTimeout(timer);
      // why: like a pointerdown outside the desktop menu, a drag from the pressing finger closes it.
      if (finger.pressed) hooks.dismissMenu?.();
      if (hooks.takeover(finger.ev0)) {
        fingers.clear();
        mode = "idle";
        return;
      }
      mode = "pan";
    }
    if (mode === "pan") {
      const now = performance.now();
      const dt = Math.max(1, now - pan.speed.t);
      // why: a smoothed velocity, so a fling on release carries the speed of the last few frames.
      pan.speed = { x: 0.7 * ((finger.at.x - pan.last.x) / dt) + 0.3 * pan.speed.x, y: 0.7 * ((finger.at.y - pan.last.y) / dt) + 0.3 * pan.speed.y, t: now };
      const v = hooks.view();
      hooks.setView({ ...v, x: v.x + finger.at.x - pan.last.x, y: v.y + finger.at.y - pan.last.y });
      pan.last = { ...finger.at };
    }
  }

  function coast(speed) {
    coasting = true;
    let last = performance.now();
    const step = (now) => {
      const dt = Math.min(32, now - last);
      last = now;
      const v = hooks.view();
      hooks.setView({ ...v, x: v.x + speed.x * dt, y: v.y + speed.y * dt });
      const damp = 0.94 ** (dt / 16);
      speed = { x: speed.x * damp, y: speed.y * damp };
      if (Math.hypot(speed.x, speed.y) > 0.03) fling = requestAnimationFrame(step);
      else {
        coasting = false;
        hooks.done();
      }
    };
    fling = requestAnimationFrame(step);
  }

  function up(ev) {
    const finger = fingers.get(ev.pointerId);
    if (!finger) return;
    clearTimeout(timer);
    fingers.delete(ev.pointerId);
    if (mode === "pinch") {
      // why: lifting one finger of a pinch carries on as a pan with the other, without a jump.
      if (fingers.size === 1) {
        mode = "pan";
        const rest = [...fingers.values()][0];
        rest.moved = true;
        pan = { last: { ...rest.at }, speed: { x: 0, y: 0, t: performance.now() } };
      } else if (fingers.size >= 2) begin();
      else {
        mode = "idle";
        hooks.done();
      }
      return;
    }
    if (mode === "pan") {
      mode = "idle";
      const fast = Math.hypot(pan.speed.x, pan.speed.y) > 0.25 && performance.now() - pan.speed.t < 80 && ev.type === "pointerup";
      if (fast) coast(pan.speed);
      else hooks.done();
      return;
    }
    mode = "idle";
    if (finger.caught && ev.type === "pointerup" && !finger.moved) return hooks.done();
    if (ev.type !== "pointerup" || finger.pressed || performance.now() - finger.t0 > TAP_MS) return;
    const at = local(ev);
    if (lastTap && performance.now() - lastTap.t < DOUBLE_MS && Math.hypot(at.x - lastTap.x, at.y - lastTap.y) < DOUBLE_PX) {
      lastTap = null;
      hooks.doubleTap(ev);
    } else {
      lastTap = { ...at, t: performance.now() };
      hooks.tap(ev);
    }
  }

  el.addEventListener("pointermove", move);
  el.addEventListener("pointerup", up);
  el.addEventListener("pointercancel", up);
  return { down, active: () => fingers.size > 0 };
}
