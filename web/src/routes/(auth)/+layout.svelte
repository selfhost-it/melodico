<script lang="ts">
  import Wall from '../../lib/auth/Wall.svelte';
  import Logo from '../../lib/shell/Logo.svelte';
  import type { LayoutProps } from './$types';

  // Sign-in and password reset share a card over the cover wall.
  let { children }: LayoutProps = $props();
</script>

<div class="auth">
  <Wall />
  <main id="main">
    <div class="logo" role="img" aria-label="melodico"><Logo flush /></div>
    {@render children()}
  </main>
</div>

<style>
  .auth {
    position: relative;
    display: grid;
    place-items: center;
    box-sizing: border-box;
    min-height: 100dvh;
    padding: clamp(16px, 4vw, 56px);
    overflow: clip;
  }

  main {
    position: relative;
    display: flex;
    box-sizing: border-box;
    flex-direction: column;
    gap: 24px;
    width: min(100%, clamp(400px, 26vw, 480px));
    padding: 40px;
    border-radius: var(--radius-island);
    background: rgba(17, 17, 23, 0.86);
    backdrop-filter: blur(18px);
    box-shadow:
      inset 0 1px 0 rgba(255, 255, 255, 0.09),
      inset 0 0 0 1px rgba(255, 255, 255, 0.05),
      0 30px 80px rgba(0, 0, 0, 0.6);
  }

  .logo {
    width: 168px;
  }

  .logo :global(svg) {
    display: block;
    width: 100%;
    height: auto;
  }

  main :global(h1.page-title) {
    margin: 0;
    font-size: 2.5rem;
    line-height: 1;
    letter-spacing: -0.03em;
    overflow-wrap: anywhere;
  }

  main :global(.auth-sub) {
    margin: -16px 0 0;
    color: var(--text-muted);
    font-size: var(--font-size-lg);
    overflow-wrap: anywhere;
  }

  main :global(.auth-form) {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  main :global(.auth-submit) {
    width: 100%;
  }

  main :global(.auth-submit.btn-primary) {
    min-height: 56px;
    gap: 10px;
    font-size: 1rem;
    font-weight: 700;
  }

  main :global(.auth-submit[aria-disabled='true']:not([aria-busy='true'])) {
    opacity: 0.45;
    cursor: not-allowed;
  }

  main :global(.auth-foot) {
    margin: 0;
    color: var(--text-subtle);
    font-size: var(--font-size-md);
  }

  @media (max-width: 600px) {
    .auth {
      display: flow-root;
      padding: 0;
    }

    main {
      width: 100%;
      min-height: calc(100dvh - 120px);
      margin-top: 120px;
      padding: 28px 28px 32px;
      border-radius: var(--radius-island) var(--radius-island) 0 0;
      background: #111117;
      backdrop-filter: none;
      box-shadow:
        inset 0 1px 0 rgba(255, 255, 255, 0.09),
        inset 0 0 0 1px rgba(255, 255, 255, 0.05);
    }

    main :global(h1.page-title) {
      font-size: var(--font-size-stat);
    }
  }
</style>
