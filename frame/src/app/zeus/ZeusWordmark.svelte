<script lang="ts">
  let { height = 46 }: { height?: number } = $props();
</script>

<!-- Approved B-variant Zeus Wordmark: sculpted Z with deepened Didone concave brackets
     and 59-degree parallel accent facet, paired with optically kerned editorial eus.
     100% identical vector geometry across Storm Night (#8FA9BD) and Dawn Sky (#8C5B2B). -->
<svg
  class="zeus-wordmark"
  style:height={`${height}px`}
  viewBox="0 0 364 116"
  fill="none"
  xmlns="http://www.w3.org/2000/svg"
  role="img"
  aria-label="Zeus"
>
  <!-- Sculpted Z (main body — identical geometry to the approved B-variant App Icon) -->
  <path
    fill="currentColor"
    d="
      M 16 14
      H 84
      L 36 98
      H 72
      C 90 98 100 88 104 69
      H 110
      L 106 108
      H 12
      L 60 24
      H 45
      C 27 24 17 34 13 53
      H 7
      L 11 14
      Z
    "
  />
  <!-- Parallel 59-degree Architectural Right Facet (Slate Cerulean / Raw Ochre) -->
  <path
    fill="var(--zeus-native-glow, #8fa9bd)"
    d="
      M 91 14
      H 105
      L 57 98
      H 43
      Z
    "
  />
  <!-- Editorial sculpted "eus" optically kerned tight under Z's upper right overhang -->
  <text
    x="114"
    y="107"
    fill="currentColor"
    font-family="Georgia, 'Times New Roman', 'Bodoni MT', 'Yu Mincho', serif"
    font-size="108"
    font-weight="600"
    letter-spacing="-2.5"
  >eus</text>
</svg>

<style>
  .zeus-wordmark {
    display: block;
    width: auto;
    color: currentColor;
    user-select: none;
  }
</style>
