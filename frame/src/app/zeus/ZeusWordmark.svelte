<script lang="ts">
  let { height = 66 }: { height?: number } = $props();
</script>

<!-- Approved Option 1 Zeus Wordmark: 1:2 parallel down-left through-cut split Z
     (identical to the App Icon) paired with 1:1 native-rendered editorial serif "eus". -->
<span class="zeus-wordmark" style:--wm-h={`${height}px`} role="img" aria-label="Zeus">
  <svg
    class="zeus-wordmark-z"
    viewBox="32 36 194 184"
    fill="none"
    shape-rendering="geometricPrecision"
    xmlns="http://www.w3.org/2000/svg"
    aria-hidden="true"
  >
    <path
      fill="currentColor"
      d="
        M 46 52
        H 152
        L 76 204
        H 42
        L 110 68
        H 100
        C 74 68 58 84 52 114
        H 42
        Z
      "
    />
    <path
      fill="var(--zeus-native-glow, #8fa9bd)"
      d="
        M 168 52
        H 202
        L 134 188
        H 154
        C 182 188 198 172 204 142
        H 214
        L 208 204
        H 92
        Z
      "
    />
  </svg><span class="zeus-wordmark-eus" aria-hidden="true">eus</span>
</span>

<style>
  .zeus-wordmark {
    display: inline-flex;
    align-items: flex-end;
    line-height: 1;
    color: currentColor;
    user-select: none;
  }

  .zeus-wordmark-z {
    display: block;
    width: calc(var(--wm-h) * 1.054);
    height: var(--wm-h);
    flex: none;
  }

  .zeus-wordmark-eus {
    font-family: Georgia, "Times New Roman", "Yu Mincho", serif;
    font-size: calc(var(--wm-h) * 0.88);
    font-weight: 600;
    line-height: 0.80;
    letter-spacing: -0.025em;
    margin-left: calc(var(--wm-h) * -0.05);
    margin-bottom: calc(var(--wm-h) * 0.06);
    text-rendering: geometricPrecision;
    -webkit-font-smoothing: antialiased;
  }
</style>
