import { tick } from 'svelte';

/**
 * After the row with the focus left the list of `section`: the focus goes to the button of the row now at
 * `row`, counting those with a button, or of the one before it, or to the title once none is left. A focus
 * that is elsewhere, as on a row that stayed, does not move.
 */
export async function focusRow(section: HTMLElement | undefined, row: number): Promise<void> {
  await tick();
  if (!section || document.activeElement !== document.body) return;
  const buttons = section.querySelectorAll<HTMLElement>('li button');
  const title = section.querySelector<HTMLElement>('h2, h3')!;
  title.tabIndex = -1;
  (buttons[row] ?? buttons[row - 1] ?? title).focus();
}
