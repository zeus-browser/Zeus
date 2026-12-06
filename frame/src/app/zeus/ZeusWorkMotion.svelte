<script lang="ts">
  import { onMount } from "svelte";

  let {
    variant,
    size = 60,
    running = false,
    parallelCount = 1,
    pulseSeq = 0,
    reduced = false,
  }: {
    variant: "astrolabe" | "meridian";
    size?: number;
    running?: boolean;
    parallelCount?: number;
    pulseSeq?: number;
    reduced?: boolean;
  } = $props();

  let canvasEl = $state<HTMLCanvasElement | null>(null);
  let svgEl = $state<SVGSVGElement | null>(null);
  let wasRunning = false;
  let lastPulse = 0;

  const ANGLE = (59 * Math.PI) / 180;
  const DX = Math.cos(ANGLE);
  const DY = -Math.sin(ANGLE);

  function stepSpring(s: { x: number; v: number }, target: number, k: number, c: number, dt: number, m = 1) {
    const a = (k * (target - s.x) - c * s.v) / m;
    s.v += a * dt;
    s.x += s.v * dt;
  }

  function themePalette() {
    const dark = document.documentElement.dataset.theme === "dark";
    return dark
      ? { accent: "#8FA9BD", accentRgb: "143,169,189", ink: "#ECEEF2" }
      : { accent: "#8C5B2B", accentRgb: "140,91,43", ink: "#1F1C18" };
  }

  // Meridian Loom state
  const meridian = {
    t: 0,
    flashT: 0,
    lockT: 0,
    slits: [
      { pos: { x: 0.5, v: 0 }, gap: { x: 0, v: 0 }, targetX: 0.5, active: false },
      { pos: { x: 0.5, v: 0 }, gap: { x: 0, v: 0 }, targetX: 0.5, active: false },
      { pos: { x: 0.5, v: 0 }, gap: { x: 0, v: 0 }, targetX: 0.5, active: false },
    ],
    solitons: [] as { x0: number; age: number }[],
  };

  // Barometric Astrolabe state
  const astro = {
    t: 0,
    split: { x: 0, v: 0 },
    clench: { x: 0, v: 0 },
    seamFlash: 0,
    ringPulse: null as { r: number; alpha: number } | null,
    ticksLit: new Float32Array(36),
    sats: [
      { angle: 20, speed: 34, radius: { x: 24, v: 0 }, baseR: 24, arcLen: { x: 0, v: 0 }, active: false },
      { angle: 145, speed: 66, radius: { x: 21.5, v: 0 }, baseR: 21.5, arcLen: { x: 0, v: 0 }, active: false },
      { angle: 265, speed: 46, radius: { x: 26.5, v: 0 }, baseR: 26.5, arcLen: { x: 0, v: 0 }, active: false },
    ],
  };

  $effect(() => {
    const count = Math.max(1, Math.min(3, parallelCount));
    if (running && !wasRunning) {
      meridian.flashT = 0.28;
      astro.split.v += 18;
    } else if (!running && wasRunning) {
      meridian.lockT = 0.26;
      astro.seamFlash = 0.22;
    }
    wasRunning = running;

    const targets = count === 1 ? [0.5] : count === 2 ? [0.36, 0.64] : [0.28, 0.5, 0.72];
    meridian.slits.forEach((s, i) => {
      s.active = running && i < count;
      s.targetX = targets[i] ?? 0.5;
    });
    astro.sats.forEach((s, i) => {
      s.active = running && i < count;
    });
  });

  $effect(() => {
    if (pulseSeq > lastPulse && running) {
      lastPulse = pulseSeq;
      const activeIdx = meridian.slits
        .map((s, i) => (s.active ? i : -1))
        .filter((i) => i >= 0);
      const idx = activeIdx.length ? activeIdx[pulseSeq % activeIdx.length]! : 0;
      const slit = meridian.slits[idx]!;
      slit.gap.v += 120;
      const w = canvasEl?.clientWidth || 640;
      meridian.solitons.push({ x0: slit.pos.x * w, age: 0 });

      astro.clench.v -= 26;
      const sat = astro.sats[idx] ?? astro.sats[0]!;
      sat.radius.v += 52;
      astro.ringPulse = { r: 24, alpha: 0.88 };
    }
  });

  function polarArc(cx: number, cy: number, r: number, startDeg: number, lenDeg: number): string {
    if (lenDeg < 0.5) return "";
    const a0 = ((startDeg - 90) * Math.PI) / 180;
    const a1 = ((startDeg + lenDeg - 90) * Math.PI) / 180;
    const x0 = cx + r * Math.cos(a0);
    const y0 = cy + r * Math.sin(a0);
    const x1 = cx + r * Math.cos(a1);
    const y1 = cy + r * Math.sin(a1);
    return `M ${x0.toFixed(2)} ${y0.toFixed(2)} A ${r.toFixed(2)} ${r.toFixed(2)} 0 ${lenDeg > 180 ? 1 : 0} 1 ${x1.toFixed(2)} ${y1.toFixed(2)}`;
  }

  onMount(() => {
    let raf = 0;
    let last = performance.now();

    function drawMeridian(dt: number) {
      if (!canvasEl) return;
      const ctx = canvasEl.getContext("2d");
      if (!ctx) return;
      const dpr = window.devicePixelRatio || 1;
      const w = canvasEl.clientWidth || 600;
      const h = canvasEl.clientHeight || 36;
      if (canvasEl.width !== Math.round(w * dpr) || canvasEl.height !== Math.round(h * dpr)) {
        canvasEl.width = Math.round(w * dpr);
        canvasEl.height = Math.round(h * dpr);
      }
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.clearRect(0, 0, w, h);

      meridian.t += dt;
      if (meridian.flashT > 0) meridian.flashT = Math.max(0, meridian.flashT - dt);
      if (meridian.lockT > 0) meridian.lockT = Math.max(0, meridian.lockT - dt);

      for (const s of meridian.slits) {
        if (reduced) {
          s.pos.x = s.targetX;
          s.gap.x = s.active ? 9 : 0;
        } else {
          stepSpring(s.pos, s.targetX, s.active ? 140 : 160, s.active ? 22 : 26, dt);
          stepSpring(s.gap, s.active ? 9 : 0, s.active ? 320 : 180, s.active ? 22 : 25, dt);
        }
      }
      for (const sol of meridian.solitons) sol.age += dt;
      meridian.solitons = meridian.solitons.filter((sol) => sol.age < 1.0);

      const T = themePalette();
      const cy = h / 2;

      ctx.strokeStyle = `rgba(${T.accentRgb}, 0.16)`;
      ctx.lineWidth = 0.75;
      ctx.beginPath();
      ctx.moveTo(0, cy);
      ctx.lineTo(w, cy);
      ctx.stroke();

      if (!running && meridian.lockT <= 0 && meridian.slits.every((s) => s.gap.x < 0.3)) {
        return;
      }

      const spacing = 14;
      for (let x = -16; x < w + 16; x += spacing) {
        let wave = 0;
        let boost = 0;
        if (!reduced) {
          for (const s of meridian.slits) {
            if (!s.active && s.gap.x < 0.4) continue;
            const sx = s.pos.x * w;
            const env = Math.exp(-Math.abs(x - sx) / 48);
            wave += 3.5 * Math.sin(0.055 * x - 2.4 * meridian.t) * env * Math.min(1, s.gap.x / 8);
          }
          for (const sol of meridian.solitons) {
            const front = sol.age * 480;
            const d = Math.min(Math.abs(sol.x0 - x - front), Math.abs(x - sol.x0 - front));
            if (d < 26) boost = Math.max(boost, Math.exp(-d / 10) * Math.exp(-sol.age * 2.2));
          }
        }
        const halfLen = 7 + wave + boost * 8;
        const alpha = Math.min(0.9, 0.16 + Math.abs(wave) * 0.03 + boost * 0.68);
        ctx.strokeStyle = `rgba(${T.accentRgb}, ${alpha.toFixed(3)})`;
        ctx.lineWidth = 0.75 + boost * 0.5;
        ctx.beginPath();
        ctx.moveTo(x - DX * halfLen, cy - DY * halfLen);
        ctx.lineTo(x + DX * halfLen, cy + DY * halfLen);
        ctx.stroke();
      }

      const nx = -DY;
      const ny = DX;
      for (const s of meridian.slits) {
        if (s.gap.x < 0.3 && !s.active) continue;
        const sx = s.pos.x * w;
        const halfGap = Math.max(0, s.gap.x) * 0.5;
        const bladeHalf = 14;

        ctx.strokeStyle = T.accent;
        ctx.lineWidth = 1.25;
        for (const offset of [-halfGap, halfGap]) {
          const ox = sx + nx * offset;
          const oy = cy + ny * offset;
          ctx.beginPath();
          ctx.moveTo(ox - DX * bladeHalf, oy - DY * bladeHalf);
          ctx.lineTo(ox + DX * bladeHalf, oy + DY * bladeHalf);
          ctx.stroke();
        }
      }

      if (meridian.lockT > 0 && !reduced) {
        const p = meridian.lockT / 0.26;
        const sx = w * 0.5;
        const tickW = 8 * p;
        ctx.strokeStyle = T.accent;
        ctx.lineWidth = 1.25;
        ctx.beginPath();
        ctx.moveTo(sx - tickW, cy);
        ctx.lineTo(sx + tickW, cy);
        ctx.moveTo(sx - DX * 14, cy - DY * 14);
        ctx.lineTo(sx + DX * 14, cy + DY * 14);
        ctx.stroke();
      }
    }

    function drawAstro(dt: number) {
      if (!svgEl) return;
      astro.t += dt;
      const isActive = astro.sats.some((s) => s.active);
      if (reduced) {
        astro.split.x = isActive ? 1 : 0;
        astro.clench.x = 0;
        astro.sats.forEach((s, i) => {
          s.arcLen.x = s.active ? 24 + i * 3 : 0;
          s.radius.x = s.baseR;
        });
      } else {
        stepSpring(astro.split, isActive ? 1 : 0, isActive ? 260 : 360, isActive ? 24 : 28, dt, 1.05);
        stepSpring(astro.clench, 0, 500, 22, dt, 1);
        if (astro.seamFlash > 0) astro.seamFlash = Math.max(0, astro.seamFlash - dt);
        if (astro.ringPulse) {
          astro.ringPulse.r += dt * 32;
          astro.ringPulse.alpha -= dt * 3.0;
          if (astro.ringPulse.alpha <= 0) astro.ringPulse = null;
        }
        for (let i = 0; i < 36; i++) {
          astro.ticksLit[i] = Math.max(0, (astro.ticksLit[i] ?? 0) - dt * 3.8);
        }
        astro.sats.forEach((s, idx) => {
          if (s.active) {
            const mod = 0.65 + 0.55 * Math.sin(astro.t * (1.2 + idx * 0.4) + idx);
            s.angle = (s.angle + s.speed * mod * dt) % 360;
            const tickIdx = Math.floor((((s.angle % 360) + 360) % 360) / 10) % 36;
            astro.ticksLit[tickIdx] = 1;
          }
          stepSpring(s.radius, s.baseR, 420, 20, dt);
          stepSpring(s.arcLen, s.active ? 24 + idx * 3 : 0, 220, 24, dt);
        });
      }

      const T = themePalette();
      const breathe = isActive && !reduced ? Math.sin(astro.t * 2.2) * 0.35 : 0;
      const sep = Math.max(0, astro.split.x * 2.3 + astro.clench.x + breathe);
      const slide = astro.split.x * 1.7;
      const ux = -DX * slide - -DY * sep * 0.5;
      const uy = -DY * slide - DX * sep * 0.5;
      const lx = DX * slide + -DY * sep * 0.5;
      const ly = DY * slide + DX * sep * 0.5;

      let ticksSvg = "";
      for (let i = 0; i < 36; i++) {
        const rad = ((i * 10 - 90) * Math.PI) / 180;
        const rIn = i % 3 === 0 ? 27.5 : 28.5;
        const rOut = 30.5;
        const op = 0.16 + (astro.ticksLit[i] ?? 0) * 0.72;
        ticksSvg += `<line x1="${(32 + rIn * Math.cos(rad)).toFixed(2)}" y1="${(32 + rIn * Math.sin(rad)).toFixed(2)}" x2="${(32 + rOut * Math.cos(rad)).toFixed(2)}" y2="${(32 + rOut * Math.sin(rad)).toFixed(2)}" stroke="${T.accent}" stroke-opacity="${op.toFixed(2)}" stroke-width="0.8"/>`;
      }

      let satsSvg = "";
      for (const s of astro.sats) {
        const d = polarArc(32, 32, s.radius.x, s.angle, s.arcLen.x);
        if (d) satsSvg += `<path d="${d}" stroke="${T.accent}" stroke-width="1.3" fill="none"/>`;
      }

      const filCurve = Math.sin(astro.t * 2.4) * 2.0 * astro.split.x;
      const filament =
        astro.split.x > 0.12
          ? `<path d="M 42 18 Q ${(32 + filCurve).toFixed(2)} ${(32 - filCurve * 0.6).toFixed(2)} 22 46" stroke="${T.accent}" stroke-opacity="${(0.65 * astro.split.x).toFixed(2)}" stroke-width="0.9" fill="none"/>`
          : "";
      const seam =
        astro.seamFlash > 0
          ? `<line x1="43" y1="17" x2="21" y2="47" stroke="${T.ink}" stroke-opacity="${(astro.seamFlash / 0.22).toFixed(2)}" stroke-width="1.4"/>`
          : "";
      const pulseRing = astro.ringPulse
        ? `<circle cx="32" cy="32" r="${astro.ringPulse.r.toFixed(2)}" stroke="${T.accent}" stroke-opacity="${astro.ringPulse.alpha.toFixed(2)}" stroke-width="1"/>`
        : "";

      svgEl.innerHTML = `
        <circle cx="32" cy="32" r="29" stroke="${T.accent}" stroke-opacity="0.14" stroke-width="0.7"/>
        ${ticksSvg}
        ${satsSvg}
        ${pulseRing}
        ${filament}
        <g transform="translate(${ux.toFixed(2)}, ${uy.toFixed(2)}) scale(0.145) translate(92, 92)">
          <path fill="${T.ink}" d="M 62 56 H 165 L 93 184 H 148 C 175 184 191 169 197 140 H 206 L 201 200 H 56 L 128 72 H 106 C 79 72 64 86 58 115 H 49 L 55 56 Z"/>
        </g>
        <g transform="translate(${lx.toFixed(2)}, ${ly.toFixed(2)}) scale(0.145) translate(92, 92)">
          <path fill="${T.accent}" d="M 176 56 H 197 L 125 184 H 104 Z"/>
        </g>
        ${seam}
      `;
    }

    function tick(now: number) {
      const dt = Math.min(0.04, (now - last) / 1000);
      last = now;
      if (variant === "meridian") drawMeridian(dt);
      else drawAstro(dt);
      raf = requestAnimationFrame(tick);
    }
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  });
</script>

{#if variant === "astrolabe"}
  <svg
    bind:this={svgEl}
    class="zeus-astrolabe"
    width={size}
    height={size}
    viewBox="0 0 64 64"
    fill="none"
    shape-rendering="geometricPrecision"
    aria-hidden="true"
  ></svg>
{:else}
  <div class="zeus-meridian-wrap" data-running={running ? "true" : "false"} aria-hidden="true">
    <canvas bind:this={canvasEl} class="zeus-meridian-canvas"></canvas>
  </div>
{/if}

<style>
  .zeus-astrolabe {
    display: block;
    flex: none;
  }

  .zeus-meridian-wrap {
    width: 100%;
    height: 1px;
    overflow: hidden;
    transition: height 220ms cubic-bezier(0.22, 0.85, 0.3, 1);
  }

  .zeus-meridian-wrap[data-running="true"] {
    height: 36px;
  }

  .zeus-meridian-canvas {
    display: block;
    width: 100%;
    height: 36px;
  }

  @media (prefers-reduced-motion: reduce) {
    .zeus-meridian-wrap {
      transition: none;
    }
  }
</style>
