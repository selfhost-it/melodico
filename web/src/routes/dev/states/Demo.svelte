<script lang="ts">
  import PageState from '../../../lib/shell/PageState.svelte';

  // The states of a page that loads data, for development and the Playwright tests.
  let retries = $state(0);
</script>

<main lang="en">
  <h1>Page states</h1>
  <section aria-label="Loading">
    <PageState loading onretry={() => {}}><p>Content</p></PageState>
  </section>
  <section aria-label="Empty">
    <PageState empty emptyIcon="album" emptyTitle="No albums yet" onretry={() => {}}>
      <p>Content</p>
    </PageState>
  </section>
  <section aria-label="Error">
    <PageState error={retries === 0} onretry={() => retries++}>
      <p>Loaded after {retries} retry</p>
    </PageState>
  </section>
</main>

<style>
  main {
    display: flex;
    flex-direction: column;
    gap: 2rem;
    padding: 2rem;
  }
</style>
