<script lang="ts">
  import Wall from '../../lib/auth/Wall.svelte';
  import Logo from '../../lib/shell/Logo.svelte';
  import type { LayoutProps } from './$types';

  /**
   * The pages without the shell: sign-in, first start, new password.
   * The wall of covers on the left, the form on the right. Where the wall does not fit, the logo
   * stays above the form, as in the header of the setup.
   */
  let { children }: LayoutProps = $props();
</script>

<div class="auth">
  <Wall />
  <main id="main">
    <span class="logo"><Logo flush /></span>
    {@render children()}
  </main>
</div>

<style>
  .auth {
    display: flex;
    min-height: 100vh;
  }

  main {
    display: flex;
    flex: 0 0 520px;
    box-sizing: border-box;
    flex-direction: column;
    justify-content: center;
    gap: 28px;
    padding: 64px 64px 40px;
  }

  /* The parts the pages share: the heading and the line below it, 8 px apart as in the design. */
  main :global(h1.page-title) {
    margin: 0;
  }

  main :global(.auth-sub) {
    margin: -20px 0 0;
    color: var(--text-muted);
    font-size: var(--font-size-lg);
  }

  main :global(.auth-form) {
    display: flex;
    flex-direction: column;
    gap: var(--space-4);
  }

  main :global(.auth-submit) {
    width: 100%;
  }

  main :global(.auth-submit[aria-disabled='true']) {
    opacity: 0.45;
    cursor: not-allowed;
  }

  main :global(.auth-foot) {
    margin: 0;
    color: var(--text-subtle);
    font-size: var(--font-size-md);
  }

  .logo {
    display: none;
  }

  @media (max-width: 900px) {
    main {
      flex: 1;
      padding: 40px 24px;
    }

    .logo {
      display: block;
    }
  }
</style>
