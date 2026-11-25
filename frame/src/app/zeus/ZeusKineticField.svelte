<script lang="ts">
  // Deterministic, browser-owned decorative geometry: no timers, randomness,
  // page-script access or JavaScript animation loop.
  const glyphs = [
    {
      id: "west-north",
      x: 192,
      y: 121,
      radius: 58,
      rx: 12,
      ry: 8,
      period: 11,
      phase: 2,
      spin: 42,
      opacity: 0.53,
    },
    {
      id: "west-mid",
      x: 355,
      y: 252,
      radius: 42,
      rx: -9,
      ry: 15,
      period: 13,
      phase: 6,
      spin: -49,
      opacity: 0.4,
    },
    {
      id: "west-upper",
      x: 485,
      y: 75,
      radius: 28,
      rx: 8,
      ry: -11,
      period: 10,
      phase: 4,
      spin: 37,
      opacity: 0.46,
    },
    {
      id: "west-lower",
      x: 143,
      y: 472,
      radius: 44,
      rx: 13,
      ry: -8,
      period: 14,
      phase: 7,
      spin: -44,
      opacity: 0.47,
    },
    {
      id: "west-floor",
      x: 328,
      y: 688,
      radius: 64,
      rx: -10,
      ry: 12,
      period: 15,
      phase: 3,
      spin: 55,
      opacity: 0.48,
    },
    {
      id: "west-edge",
      x: 53,
      y: 744,
      radius: 32,
      rx: 8,
      ry: 9,
      period: 12,
      phase: 9,
      spin: -36,
      opacity: 0.4,
    },
    {
      id: "east-north",
      x: 1317,
      y: 136,
      radius: 51,
      rx: -14,
      ry: 10,
      period: 12,
      phase: 8,
      spin: -51,
      opacity: 0.53,
    },
    {
      id: "east-upper",
      x: 1520,
      y: 113,
      radius: 36,
      rx: 9,
      ry: -10,
      period: 10,
      phase: 5,
      spin: 38,
      opacity: 0.49,
    },
    {
      id: "east-mid",
      x: 1445,
      y: 357,
      radius: 63,
      rx: -12,
      ry: -13,
      period: 16,
      phase: 11,
      spin: 57,
      opacity: 0.42,
    },
    {
      id: "east-lower",
      x: 1550,
      y: 599,
      radius: 48,
      rx: 11,
      ry: 12,
      period: 14,
      phase: 4,
      spin: -49,
      opacity: 0.52,
    },
    {
      id: "east-floor",
      x: 1352,
      y: 742,
      radius: 40,
      rx: -10,
      ry: 9,
      period: 12,
      phase: 10,
      spin: 41,
      opacity: 0.43,
    },
    {
      id: "east-edge",
      x: 1640,
      y: 746,
      radius: 30,
      rx: 9,
      ry: -11,
      period: 11,
      phase: 1,
      spin: -40,
      opacity: 0.49,
    },
  ] as const;

  const nodes = [
    { id: "a", x: 111, y: 185, rx: 8, ry: 14, period: 9, phase: 3 },
    { id: "b", x: 289, y: 395, rx: -12, ry: 7, period: 13, phase: 5 },
    { id: "c", x: 526, y: 573, rx: 8, ry: -12, period: 11, phase: 8 },
    { id: "d", x: 1245, y: 260, rx: 11, ry: -9, period: 10, phase: 7 },
    { id: "e", x: 1399, y: 538, rx: -13, ry: 10, period: 15, phase: 3 },
    { id: "f", x: 1581, y: 678, rx: 8, ry: 12, period: 12, phase: 6 },
  ] as const;

  function polygonPoints(radius: number, vertices: number, phase = Math.PI / 6) {
    return Array.from({ length: vertices }, (_, index) => {
      const angle = (index * Math.PI * 2) / vertices + phase;
      return `${(Math.cos(angle) * radius).toFixed(2)},${(Math.sin(angle) * radius).toFixed(2)}`;
    }).join(" ");
  }
</script>

<svg
  class="zeus-kinetic-field"
  viewBox="0 0 1672 850"
  preserveAspectRatio="xMidYMid slice"
  fill="none"
  aria-hidden="true"
  focusable="false"
>
  <!-- Independent sinusoidal phase orbits of crystalline polygons. -->
  {#each glyphs as glyph (glyph.id)}
    <g transform={`translate(${glyph.x} ${glyph.y})`} opacity={glyph.opacity}>
      <g
        class="zeus-parametric-orbit"
        style={`--orbit-x:${glyph.rx}px;--orbit-y:${glyph.ry}px;--orbit-period:${glyph.period}s;--orbit-phase:-${glyph.phase}s`}
      >
        <g
          class="zeus-parametric-turn"
          style={`--spin-period:${Math.abs(glyph.spin)}s;--spin-sign:${glyph.spin < 0 ? "-1" : "1"}`}
        >
          <polygon points={polygonPoints(glyph.radius, 6)} stroke="white" stroke-width=".9" />
          <polygon
            points={polygonPoints(glyph.radius * 0.74, 6, 0)}
            stroke="#D5E8FF"
            stroke-opacity=".63"
            stroke-width=".66"
          />
          <circle
            r={glyph.radius * 0.42}
            stroke="#F1E4FF"
            stroke-opacity=".6"
            stroke-width=".75"
            stroke-dasharray="3 8"
          />
          <path
            d={`M ${-glyph.radius} 0 H ${glyph.radius} M 0 ${-glyph.radius} V ${glyph.radius}`}
            stroke="white"
            stroke-opacity=".27"
            stroke-width=".6"
          />
        </g>
      </g>
    </g>
  {/each}
  <!-- Separately orbiting star points create changing relationships to static lines. -->
  {#each nodes as point (point.id)}
    <g transform={`translate(${point.x} ${point.y})`}>
      <g
        class="zeus-parametric-orbit"
        style={`--orbit-x:${point.rx}px;--orbit-y:${point.ry}px;--orbit-period:${point.period}s;--orbit-phase:-${point.phase}s`}
      >
        <circle r="13" fill="#E1EEFF" opacity=".12" />
        <circle r="3.1" fill="white" opacity=".87" />
        <circle r="9" stroke="#E4F0FF" stroke-width=".8" stroke-opacity=".58" />
      </g>
    </g>
  {/each}
</svg>
