/** Motion effects that react to the mouse and to scrolling (Settings → Look → Motion).
 *
 *  1. Magnetic buttons: main buttons lean toward the mouse and snap back.
 *  2. Cursor spotlight: card borders near the mouse light up.
 *  3. Tilt cards: server cards lean with the mouse.
 *  4. Scroll reveal: sections fade in the first time they come into view.
 *  5. Sticky top bar: it shrinks and turns frosted glass once you scroll.
 *  6. Hover feedback, 7. menus and dialogs that open smoothly, 9. smooth scrolling:
 *     styles.css, under html[data-motion].
 *  8. Custom cursor: a dot and a ring that grows over anything clickable (its own switch).
 * 10. Back to top: a button once you've scrolled down (App).
 *
 *  Phones (no mouse) and "reduce motion" in the system settings get only the
 *  calm parts: no tilting, magnets, spotlight or custom cursor. */

const CARDS = ".card, .stat-tile, .action-card, .page-card, .catalog-item, .setup-card, .hit, .mod-row";
const MAGNETS = ".btn.play, .btn.primary";
const TILT = ".card";
const REVEAL = ".main > :not(.topbar):not(.live-bg):not(.video-bg):not(.back-to-top), .card, .stat-tile, .action-card";

export function reducedMotion(): boolean {
  return window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false;
}
export function hasMouse(): boolean {
  return window.matchMedia?.("(hover: hover) and (pointer: fine)").matches ?? true;
}

/** Turn the effects on for the page; returns a function that turns them off again. */
export function startMotion(main: HTMLElement, opts: { cursor: boolean }): () => void {
  const root = document.documentElement;
  const calm = reducedMotion();
  const mouse = hasMouse() && !calm;
  root.dataset.motion = calm ? "calm" : "on";
  const stops: (() => void)[] = [() => delete root.dataset.motion];

  // --- 5. Sticky top bar: shrink + frosted glass after a little scrolling.
  const topbar = main.querySelector<HTMLElement>(".topbar");
  const onScroll = () => {
    topbar?.classList.toggle("scrolled", main.scrollTop > 12);
    main.classList.toggle("scrolled-far", main.scrollTop > 500);
  };
  main.addEventListener("scroll", onScroll, { passive: true });
  onScroll();
  stops.push(() => {
    main.removeEventListener("scroll", onScroll);
    topbar?.classList.remove("scrolled");
    main.classList.remove("scrolled-far");
  });

  // --- 4. Scroll reveal: each element fades in once, the first time it's seen.
  if (!calm && "IntersectionObserver" in window) {
    const seen = new WeakSet<Element>();
    const io = new IntersectionObserver(
      (entries) => {
        for (const e of entries) {
          if (!e.isIntersecting) continue;
          const el = e.target as HTMLElement;
          // A little stagger for cards that appear together.
          const i = Array.prototype.indexOf.call(el.parentElement?.children ?? [], el);
          el.style.setProperty("--reveal-delay", `${Math.min(Math.max(i, 0), 8) * 40}ms`);
          el.classList.add("revealed");
          io.unobserve(el);
        }
      },
      { root: main, threshold: 0.08 },
    );
    const watch = () => {
      for (const el of main.querySelectorAll(REVEAL)) {
        if (seen.has(el)) continue;
        seen.add(el);
        el.classList.add("reveal");
        io.observe(el);
      }
    };
    watch();
    // The dashboard re-renders every few seconds: look for new elements at most every 200 ms.
    let pending = 0;
    const mo = new MutationObserver(() => {
      if (!pending) pending = window.setTimeout(() => ((pending = 0), watch()), 200);
    });
    mo.observe(main, { childList: true, subtree: true });
    stops.push(() => {
      io.disconnect();
      mo.disconnect();
      clearTimeout(pending);
      for (const el of main.querySelectorAll(".reveal")) el.classList.remove("reveal", "revealed");
    });
  }

  if (!mouse) return () => stops.forEach((s) => s());

  // --- 1, 2, 3: one mouse listener, applied at most once per frame.
  // Card positions are measured once and again only after scrolling, resizing or
  // a change on the page; each frame touches only the few cards near the mouse.
  let x = -9999;
  let y = -9999;
  let target: Element | null = null;
  let frame = 0;
  let rects: { el: HTMLElement; r: DOMRect }[] | null = null;
  const lit = new Set<HTMLElement>();
  let magnet: HTMLElement | null = null;
  let tilted: HTMLElement | null = null;
  const NEAR = 140;

  const measure = () => {
    rects = [];
    const h = window.innerHeight;
    for (const el of main.querySelectorAll<HTMLElement>(CARDS)) {
      const r = el.getBoundingClientRect();
      if (r.bottom > 0 && r.top < h && r.width > 0) rects.push({ el, r });
    }
  };
  const unlight = (el: HTMLElement) => {
    el.classList.remove("lit");
    lit.delete(el);
  };
  const apply = () => {
    frame = 0;
    if (!rects) measure();
    // 2. Spotlight on cards within ~140 px of the mouse.
    const near = new Set<HTMLElement>();
    for (const { el, r } of rects!) {
      const dx = Math.max(r.left - x, 0, x - r.right);
      const dy = Math.max(r.top - y, 0, y - r.bottom);
      if (dx > NEAR || dy > NEAR) continue;
      near.add(el);
      el.style.setProperty("--mx", `${Math.round(x - r.left)}px`);
      el.style.setProperty("--my", `${Math.round(y - r.top)}px`);
      if (!lit.has(el)) {
        el.classList.add("lit");
        lit.add(el);
      }
    }
    for (const el of [...lit]) if (!near.has(el)) unlight(el);

    // 1. Magnet: the button under the mouse leans toward it (at most ~5 px).
    const m = target?.closest<HTMLElement>(MAGNETS) ?? null;
    if (magnet && magnet !== m) {
      magnet.style.removeProperty("--mgx");
      magnet.style.removeProperty("--mgy");
    }
    magnet = m && !(m as HTMLButtonElement).disabled ? m : null;
    if (magnet) {
      const r = magnet.getBoundingClientRect();
      magnet.style.setProperty("--mgx", `${(((x - (r.left + r.width / 2)) / r.width) * 10).toFixed(1)}px`);
      magnet.style.setProperty("--mgy", `${(((y - (r.top + r.height / 2)) / r.height) * 8).toFixed(1)}px`);
    }
    // 3. Tilt: the card under the mouse leans toward it (at most 5°).
    const t = target?.closest<HTMLElement>(TILT) ?? null;
    if (tilted && tilted !== t) {
      tilted.style.removeProperty("--rx");
      tilted.style.removeProperty("--ry");
    }
    tilted = t;
    if (tilted) {
      const r = rects!.find((c) => c.el === tilted)?.r ?? tilted.getBoundingClientRect();
      tilted.style.setProperty("--rx", `${(-((y - r.top) / r.height - 0.5) * 5).toFixed(2)}deg`);
      tilted.style.setProperty("--ry", `${(((x - r.left) / r.width - 0.5) * 5).toFixed(2)}deg`);
    }
  };
  const schedule = () => {
    if (!frame) frame = requestAnimationFrame(apply);
  };
  const onMove = (e: PointerEvent) => {
    if (e.pointerType !== "mouse") return;
    x = e.clientX;
    y = e.clientY;
    target = e.target as Element | null;
    schedule();
  };
  const onLeave = () => {
    x = y = -9999;
    target = null;
    schedule();
  };
  const remeasure = () => {
    rects = null;
  };
  const onScrollMove = () => {
    rects = null;
    for (const el of [...lit]) unlight(el);
  };
  let moPending = 0;
  const cardsChanged = new MutationObserver(() => {
    if (!moPending) moPending = window.setTimeout(() => ((moPending = 0), remeasure()), 250);
  });
  cardsChanged.observe(main, { childList: true, subtree: true });
  document.addEventListener("pointermove", onMove, { passive: true });
  document.documentElement.addEventListener("pointerleave", onLeave);
  main.addEventListener("scroll", onScrollMove, { passive: true });
  window.addEventListener("resize", remeasure);
  stops.push(() => {
    document.removeEventListener("pointermove", onMove);
    document.documentElement.removeEventListener("pointerleave", onLeave);
    main.removeEventListener("scroll", onScrollMove);
    window.removeEventListener("resize", remeasure);
    cardsChanged.disconnect();
    clearTimeout(moPending);
    cancelAnimationFrame(frame);
    for (const el of [...lit]) unlight(el);
    magnet?.style.removeProperty("--mgx");
    magnet?.style.removeProperty("--mgy");
    tilted?.style.removeProperty("--rx");
    tilted?.style.removeProperty("--ry");
  });

  // --- 8. Custom cursor: a dot that follows exactly and a ring that trails behind.
  if (opts.cursor) stops.push(customCursor());

  return () => stops.forEach((s) => s());
}

function customCursor(): () => void {
  const root = document.documentElement;
  const dot = document.createElement("div");
  const ring = document.createElement("div");
  dot.className = "cursor-dot";
  ring.className = "cursor-ring";
  document.body.append(dot, ring);
  root.dataset.cursor = "";
  let x = -100;
  let y = -100;
  let rx = -100;
  let ry = -100;
  let raf = 0;
  const tick = () => {
    rx += (x - rx) * 0.2;
    ry += (y - ry) * 0.2;
    ring.style.transform = `translate(${rx}px, ${ry}px)`;
    raf = Math.abs(x - rx) + Math.abs(y - ry) > 0.3 ? requestAnimationFrame(tick) : 0;
  };
  const onMove = (e: PointerEvent) => {
    if (e.pointerType !== "mouse") return;
    x = e.clientX;
    y = e.clientY;
    dot.style.transform = `translate(${x}px, ${y}px)`;
    const target = e.target as Element | null;
    const clickable = !!target?.closest("button, a, [role=button], input, select, textarea, label, .card, .catalog-item");
    ring.classList.toggle("big", clickable);
    if (!raf) raf = requestAnimationFrame(tick);
  };
  const onDown = () => ring.classList.add("press");
  const onUp = () => ring.classList.remove("press");
  const hide = () => root.classList.add("cursor-out");
  const show = () => root.classList.remove("cursor-out");
  document.addEventListener("pointermove", onMove, { passive: true });
  document.addEventListener("pointerdown", onDown);
  document.addEventListener("pointerup", onUp);
  root.addEventListener("pointerleave", hide);
  root.addEventListener("pointerenter", show);
  return () => {
    document.removeEventListener("pointermove", onMove);
    document.removeEventListener("pointerdown", onDown);
    document.removeEventListener("pointerup", onUp);
    root.removeEventListener("pointerleave", hide);
    root.removeEventListener("pointerenter", show);
    cancelAnimationFrame(raf);
    dot.remove();
    ring.remove();
    delete root.dataset.cursor;
    root.classList.remove("cursor-out");
  };
}
