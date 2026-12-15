<script lang="ts">
  /**
   * A shimmering block in place of content that is loading. Hidden from screen readers: mark the
   * container aria-busy instead.
   */
  let {
    width = '100%',
    height = '1em',
    radius = 'var(--radius-md)'
  }: { width?: string; height?: string; radius?: string } = $props();
</script>

<span class="skeleton" aria-hidden="true" style:width style:height style:border-radius={radius}
></span>

<style>
  .skeleton {
    display: block;
    background: linear-gradient(
      90deg,
      var(--white-05) 0%,
      var(--white-12) 50%,
      var(--white-05) 100%
    );
    background-size: 200% 100%;
    animation: shimmer 1.4s ease-in-out infinite;
  }

  @keyframes shimmer {
    from {
      background-position: 100% 0;
    }
    to {
      background-position: -100% 0;
    }
  }
</style>
