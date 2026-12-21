<script lang="ts">
  let { on }: { on: boolean } = $props();
</script>

<span class="dot" class:on aria-hidden="true"></span>

<style>
  .dot {
    display: inline-block;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--text-subtle);
  }

  .on {
    background: var(--live);
    animation: pulse 1.6s ease-in-out infinite;
  }

  @keyframes pulse {
    50% {
      opacity: 0.35;
    }
  }
</style>
