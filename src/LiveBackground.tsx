import { useEffect, useRef } from "react";

/**
 * Animated backgrounds behind the main area (Settings → Look → Live).
 * Light on the CPU: about 30 frames a second, paused while the window is hidden,
 * and a still picture for people who turned off motion in their system settings.
 */
export function LiveBackground({ kind, accent: accentProp, preview = false }: { kind: string; accent: string; preview?: boolean }) {
  const ref = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const canvas = ref.current;
    const main = canvas?.parentElement;
    if (!canvas || !main) return;
    const ctx = canvas.getContext("2d")!;
    const css = getComputedStyle(document.documentElement);
    const accent = accentProp || css.getPropertyValue("--accent").trim() || "#4c8dff";
    const bg = css.getPropertyValue("--bg-2").trim() || "#13161a";
    const still = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    let w = 0, h = 0, dpr = 1;

    // Cover the main area (not the sidebar), staying put while it scrolls.
    // A preview (Settings → Look) just fills its own little box.
    const fit = () => {
      dpr = Math.min(window.devicePixelRatio || 1, 1.5);
      if (preview) {
        // Drawn as if 3× bigger and shrunk, so it looks like the full background zoomed out.
        const k = 3;
        const r = main.getBoundingClientRect();
        canvas.width = Math.round(Math.max(1, r.width) * dpr);
        canvas.height = Math.round(Math.max(1, r.height) * dpr);
        w = Math.max(1, r.width) * k;
        h = Math.max(1, r.height) * k;
        ctx.setTransform(dpr / k, 0, 0, dpr / k, 0, 0);
        return;
      }
      const r = main.getBoundingClientRect();
      w = Math.max(1, r.width);
      h = Math.max(1, window.innerHeight - Math.max(0, r.top));
      canvas.style.left = `${r.left}px`;
      canvas.style.top = `${Math.max(0, r.top)}px`;
      canvas.style.width = `${w}px`;
      canvas.style.height = `${h}px`;
      canvas.width = Math.round(w * dpr);
      canvas.height = Math.round(h * dpr);
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    };
    fit();
    const draw = SCENES[kind]?.(ctx, () => ({ w, h }), accent, bg) ?? SCENES.stars(ctx, () => ({ w, h }), accent, bg);
    // Resizing clears the canvas: with motion off (one still picture), draw it again.
    const onResize = () => {
      fit();
      if (still) draw(0, 0);
    };
    const ro = new ResizeObserver(onResize);
    ro.observe(main);
    window.addEventListener("resize", onResize);

    let raf = 0, last = 0, t = 0;
    const loop = (now: number) => {
      raf = requestAnimationFrame(loop);
      if (document.hidden || now - last < 33) return;
      const dt = Math.min(0.1, (now - last) / 1000 || 0.033);
      last = now;
      t += dt;
      draw(t, dt);
    };
    if (still) draw(0, 0);
    else raf = requestAnimationFrame(loop);
    return () => {
      cancelAnimationFrame(raf);
      ro.disconnect();
      window.removeEventListener("resize", onResize);
    };
  }, [kind, accentProp, preview]);

  return <canvas ref={ref} className={preview ? "live-preview" : "live-bg"} aria-hidden />;
}

type Size = () => { w: number; h: number };
type Scene = (ctx: CanvasRenderingContext2D, size: Size, accent: string, bg: string) => (t: number, dt: number) => void;

const rand = (a: number, b: number) => a + Math.random() * (b - a);

/** "#rrggbb" + alpha → rgba(); other colour formats are passed through. */
function alpha(c: string, a: number) {
  const m = /^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(c);
  return m ? `rgba(${parseInt(m[1], 16)},${parseInt(m[2], 16)},${parseInt(m[3], 16)},${a})` : c;
}

const SCENES: Record<string, Scene> = {
  stars(ctx, size, _accent, bg) {
    const s = Array.from({ length: 220 }, () => ({ x: rand(-1, 1), y: rand(-1, 1), z: rand(0.05, 1) }));
    return (_t, dt) => {
      const { w, h } = size();
      ctx.fillStyle = bg;
      ctx.fillRect(0, 0, w, h);
      for (const p of s) {
        p.z -= dt * 0.08;
        if (p.z <= 0.02) Object.assign(p, { x: rand(-1, 1), y: rand(-1, 1), z: 1 });
        const x = w / 2 + (p.x / p.z) * w * 0.5;
        const y = h / 2 + (p.y / p.z) * h * 0.5;
        if (x < 0 || x > w || y < 0 || y > h) continue;
        const r = (1 - p.z) * 2.2;
        ctx.fillStyle = `rgba(220,230,255,${(1 - p.z) * 0.9})`;
        ctx.beginPath();
        ctx.arc(x, y, r, 0, Math.PI * 2);
        ctx.fill();
      }
    };
  },

  aurora(ctx, size, accent, bg) {
    const bands = [accent, "#3ee6a8", "#7b5cff"];
    return (t) => {
      const { w, h } = size();
      ctx.fillStyle = bg;
      ctx.fillRect(0, 0, w, h);
      ctx.globalCompositeOperation = "lighter";
      bands.forEach((c, i) => {
        const g = ctx.createLinearGradient(0, 0, 0, h * 0.8);
        g.addColorStop(0, alpha(c, 0));
        g.addColorStop(0.45, alpha(c, 0.22));
        g.addColorStop(1, alpha(c, 0));
        ctx.fillStyle = g;
        ctx.beginPath();
        ctx.moveTo(0, h);
        for (let x = 0; x <= w; x += 24) {
          const y = h * 0.35 + Math.sin(x / (180 + i * 60) + t * (0.25 + i * 0.07) + i * 2) * h * 0.12 + Math.sin(x / 90 + t * 0.6) * 12;
          ctx.lineTo(x, y);
        }
        ctx.lineTo(w, h);
        ctx.closePath();
        ctx.fill();
      });
      ctx.globalCompositeOperation = "source-over";
    };
  },

  fireflies(ctx, size, accent, bg) {
    const color = accent;
    const f = Array.from({ length: 60 }, () => ({ x: Math.random(), y: Math.random(), a: rand(0, 6), s: rand(0.3, 1) }));
    return (t, dt) => {
      const { w, h } = size();
      ctx.fillStyle = bg;
      ctx.fillRect(0, 0, w, h);
      for (const p of f) {
        p.a += dt * rand(-1, 1);
        p.x = (p.x + Math.cos(p.a) * dt * 0.012 * p.s + 1) % 1;
        p.y = (p.y + Math.sin(p.a) * dt * 0.012 * p.s + 1) % 1;
        const glow = 0.35 + 0.65 * Math.abs(Math.sin(t * p.s * 1.3 + p.a));
        const x = p.x * w, y = p.y * h;
        const g = ctx.createRadialGradient(x, y, 0, x, y, 14);
        g.addColorStop(0, alpha(color, 0.9 * glow));
        g.addColorStop(1, alpha(color, 0));
        ctx.fillStyle = g;
        ctx.beginPath();
        ctx.arc(x, y, 14, 0, Math.PI * 2);
        ctx.fill();
      }
    };
  },

  network(ctx, size, accent, bg) {
    const n = Array.from({ length: 70 }, () => ({ x: Math.random(), y: Math.random(), vx: rand(-1, 1), vy: rand(-1, 1) }));
    return (_t, dt) => {
      const { w, h } = size();
      ctx.fillStyle = bg;
      ctx.fillRect(0, 0, w, h);
      for (const p of n) {
        p.x += (p.vx * dt * 18) / w;
        p.y += (p.vy * dt * 18) / h;
        if (p.x < 0 || p.x > 1) p.vx *= -1;
        if (p.y < 0 || p.y > 1) p.vy *= -1;
      }
      const max = 150;
      for (let i = 0; i < n.length; i++) {
        const a = n[i];
        for (let j = i + 1; j < n.length; j++) {
          const b = n[j];
          const d = Math.hypot((a.x - b.x) * w, (a.y - b.y) * h);
          if (d < max) {
            ctx.strokeStyle = alpha(accent, (1 - d / max) * 0.35);
            ctx.beginPath();
            ctx.moveTo(a.x * w, a.y * h);
            ctx.lineTo(b.x * w, b.y * h);
            ctx.stroke();
          }
        }
        ctx.fillStyle = alpha(accent, 0.8);
        ctx.beginPath();
        ctx.arc(a.x * w, a.y * h, 2, 0, Math.PI * 2);
        ctx.fill();
      }
    };
  },

  snow(ctx, size, _accent, bg) {
    const f = Array.from({ length: 160 }, () => ({ x: Math.random(), y: Math.random(), r: rand(0.8, 3), s: rand(0.3, 1), p: rand(0, 6) }));
    return (t, dt) => {
      const { w, h } = size();
      ctx.fillStyle = bg;
      ctx.fillRect(0, 0, w, h);
      ctx.fillStyle = "rgba(255,255,255,0.8)";
      for (const p of f) {
        p.y += dt * 0.04 * p.s;
        if (p.y > 1.02) Object.assign(p, { y: -0.02, x: Math.random() });
        const x = p.x * w + Math.sin(t * 0.6 + p.p) * 18 * p.s;
        ctx.globalAlpha = 0.4 + p.s * 0.5;
        ctx.beginPath();
        ctx.arc(x, p.y * h, p.r, 0, Math.PI * 2);
        ctx.fill();
      }
      ctx.globalAlpha = 1;
    };
  },

  rain(ctx, size, _accent, bg) {
    const d = Array.from({ length: 180 }, () => ({ x: Math.random(), y: Math.random(), l: rand(10, 26), s: rand(0.7, 1.3) }));
    return (_t, dt) => {
      const { w, h } = size();
      ctx.fillStyle = bg;
      ctx.fillRect(0, 0, w, h);
      ctx.strokeStyle = "rgba(160,190,230,0.35)";
      ctx.lineWidth = 1;
      ctx.beginPath();
      for (const p of d) {
        p.y += dt * 1.1 * p.s;
        p.x += dt * 0.05;
        if (p.y > 1.05) Object.assign(p, { y: -0.05, x: Math.random() });
        if (p.x > 1) p.x -= 1;
        ctx.moveTo(p.x * w, p.y * h);
        ctx.lineTo(p.x * w - p.l * 0.15, p.y * h - p.l);
      }
      ctx.stroke();
    };
  },

  bubbles(ctx, size, accent, bg) {
    const b = Array.from({ length: 40 }, () => ({ x: Math.random(), y: Math.random(), r: rand(6, 34), s: rand(0.3, 1), p: rand(0, 6) }));
    return (t, dt) => {
      const { w, h } = size();
      ctx.fillStyle = bg;
      ctx.fillRect(0, 0, w, h);
      for (const p of b) {
        p.y -= dt * 0.035 * p.s;
        if (p.y < -0.1) Object.assign(p, { y: 1.1, x: Math.random() });
        const x = p.x * w + Math.sin(t * 0.8 + p.p) * 14;
        ctx.strokeStyle = alpha(accent, 0.45);
        ctx.fillStyle = alpha(accent, 0.08);
        ctx.beginPath();
        ctx.arc(x, p.y * h, p.r, 0, Math.PI * 2);
        ctx.fill();
        ctx.stroke();
      }
    };
  },

  matrix(ctx, size, _accent, bg) {
    const chars = "ｱｲｳｴｵｶｷｸｹｺｻｼｽｾｿﾀﾁﾂﾃﾄ0123456789ABCDEF";
    let cols: number[] = [];
    let lastW = 0;
    return (_t, dt) => {
      const { w, h } = size();
      const step = 16;
      if (w !== lastW) {
        lastW = w;
        cols = Array.from({ length: Math.ceil(w / step) }, () => rand(-h, 0));
        ctx.fillStyle = bg;
        ctx.fillRect(0, 0, w, h);
      }
      ctx.fillStyle = alpha(bg.startsWith("#") ? bg : "#000000", 0.12);
      ctx.fillRect(0, 0, w, h);
      ctx.font = `${step - 2}px monospace`;
      cols.forEach((y, i) => {
        ctx.fillStyle = Math.random() < 0.05 ? "#d7ffe0" : "rgba(63,220,107,0.85)";
        ctx.fillText(chars[Math.floor(Math.random() * chars.length)], i * step, y);
        cols[i] = y > h + rand(0, 400) ? 0 : y + step * dt * 12;
      });
    };
  },
};

/** Your video as the background: muted, looping, behind the main area; paused while the window is hidden. */
export function VideoBackground({ src }: { src: string }) {
  const ref = useRef<HTMLVideoElement>(null);
  useEffect(() => {
    const v = ref.current;
    const main = v?.parentElement;
    if (!v || !main) return;
    const fit = () => {
      const r = main.getBoundingClientRect();
      v.style.left = `${r.left}px`;
      v.style.top = `${Math.max(0, r.top)}px`;
      v.style.width = `${r.width}px`;
      v.style.height = `${window.innerHeight - Math.max(0, r.top)}px`;
    };
    fit();
    const ro = new ResizeObserver(fit);
    ro.observe(main);
    window.addEventListener("resize", fit);
    const vis = () => (document.hidden ? v.pause() : v.play().catch(() => {}));
    document.addEventListener("visibilitychange", vis);
    if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) v.pause();
    return () => {
      ro.disconnect();
      window.removeEventListener("resize", fit);
      document.removeEventListener("visibilitychange", vis);
    };
  }, [src]);
  return <video ref={ref} className="live-bg video-bg" src={src} autoPlay muted loop playsInline aria-hidden />;
}
