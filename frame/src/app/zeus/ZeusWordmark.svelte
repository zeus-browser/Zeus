<script lang="ts">
  let { height = 66 }: { height?: number } = $props();
</script>

<!-- Approved B-variant Zeus Wordmark: pure vector Z (identical to the App Icon) paired with
     1:1 native-rendered editorial serif "eus" so Windows DirectWrite stays razor-sharp at any DPI. -->
<span class="zeus-wordmark" style:--wm-h={`${height}px`} role="img" aria-label="Zeus">
  <svg
    class="zeus-wordmark-z"
    viewBox="0 0 116 116"
    fill="none"
    shape-rendering="geometricPrecision"
    xmlns="http://www.w3.org/2000/svg"
    aria-hidden="true"
  >
    <path
      fill="currentColor"
      d="
        M 14 14
        H 82
        L 34 98
        H 70
        C 88 98 98 88 102 69
        H 108
        L 104 108
        H 10
        L 58 24
        H 43
        C 25 24 15 34 11 53
        H 5
        L 9 14
        Z
      "
    />
    <path
      fill="var(--zeus-native-glow, #8fa9bd)"
      d="
        M 89 14
        H 103
        L 55 98
        H 41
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
    width: var(--wm-h);
    height: var(--wm-h);
    flex: none;
  }

  .zeus-wordmark-eus {
    font-family: Georgia, "Times New Roman", "Yu Mincho", serif;
    font-size: calc(var(--wm-h) * 0.88);
    font-weight: 600;
    line-height: 0.82;
    letter-spacing: -0.025em;
    margin-left: calc(var(--wm-h) * -0.04);
    margin-bottom: calc(var(--wm-h) * 0.055);
    text-rendering: geometricPrecision;
    -webkit-font-smoothing: antialiased;
  }
</style>
