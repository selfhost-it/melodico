<script lang="ts">
  import Icon from '../components/Icon.svelte';
  import { m } from '../paraglide/messages';

  /**
   * The bar of the four steps of the setup: the steps done have a check and
   * open again on a click, unless `locked` (the admin exists: the setup does not go back). On a phone
   * only the circles show: the titles stay as the names of the buttons, and the heading of the step
   * tells where the user is.
   */
  let {
    step,
    locked = false,
    go
  }: { step: number; locked?: boolean; go: (n: number) => void } = $props();

  const titles = $derived([
    m.setup_step_welcome(),
    m.setup_step_folders(),
    m.setup_step_admin(),
    m.setup_step_done()
  ]);
</script>

<nav aria-label={m.setup_steps()}>
  <ol>
    {#each titles as title, i (i)}
      {@const n = i + 1}
      {@const reach = n < step && !locked}
      <li class:last={n === titles.length}>
        <button
          type="button"
          class="step"
          class:done={n < step}
          class:current={n === step}
          aria-current={n === step ? 'step' : undefined}
          aria-disabled={!reach}
          aria-label={n < step ? m.setup_step_completed({ title }) : undefined}
          onclick={() => reach && go(n)}
        >
          <span class="dot">
            {#if n < step}<Icon name="check" size={15} />{:else}{n}{/if}
          </span>
          <span class="title">{title}</span>
          {#if n < titles.length}<span class="line" class:done={n < step} aria-hidden="true"
            ></span>{/if}
        </button>
      </li>
    {/each}
  </ol>
</nav>

<style>
  nav {
    display: flex;
    justify-content: center;
    padding: 28px 48px 0;
  }

  ol {
    display: flex;
    align-items: center;
    width: 100%;
    max-width: 760px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  li {
    display: flex;
    flex: 1;
    min-width: 0;
  }

  li.last {
    flex: none;
  }

  /* The line after a title is part of its button and fills the rest of the step. With the line beside
     the button, Firefox and WebKit sized the button narrower than its title, which ran into the line. */
  .step {
    display: flex;
    flex: 1;
    min-width: 0;
    align-items: center;
    gap: 10px;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--text-subtle);
    font: inherit;
    cursor: pointer;
  }

  .step[aria-disabled='true'] {
    cursor: default;
  }

  .dot {
    display: grid;
    box-sizing: border-box;
    flex: 0 0 32px;
    height: 32px;
    place-items: center;
    border: 2px solid var(--white-24);
    border-radius: 50%;
    font-size: var(--font-size-md);
    font-weight: 700;
  }

  li.last .step {
    flex: none;
  }

  .title {
    flex: none;
    font-size: var(--font-size-base);
    font-weight: 600;
    white-space: nowrap;
  }

  .current,
  .done {
    color: var(--text);
  }

  .current .dot {
    border-color: var(--text);
    background: var(--text);
    color: var(--bg);
  }

  .done .dot {
    border-color: var(--accent);
    background: var(--accent);
    color: var(--on-accent);
  }

  .line {
    flex: 1;
    min-width: 24px;
    height: 2px;
    margin: 0 12px 0 2px;
    border-radius: 1px;
    background: var(--white-12);
  }

  .line.done {
    background: var(--accent);
  }

  @media (max-width: 700px) {
    nav {
      padding: 20px 20px 0;
    }

    /* Hidden from sight only, as .visually-hidden: the title stays the name of its button. */
    .title {
      position: absolute;
      width: 1px;
      height: 1px;
      overflow: hidden;
      clip-path: inset(50%);
    }
  }
</style>
