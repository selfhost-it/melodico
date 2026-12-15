/** A button of a toast, such as "Aggiorna". */
export type ToastAction = { label: string; run: () => void };

/** A short message at the bottom of the screen, such as "Aggiunto alla coda". */
export type Toast = { id: number; message: string; action?: ToastAction };

/** The toasts on screen, oldest first; the Toaster shows them. */
export const toasts: Toast[] = $state([]);

let lastId = 0;

/** Shows `message` for `timeout` ms (0: until dismissed), with an optional button; returns its id. */
export function toast(message: string, timeout = 6000, action?: ToastAction): number {
  const id = ++lastId;
  toasts.push(action ? { id, message, action } : { id, message });
  if (timeout > 0) setTimeout(() => dismiss(id), timeout);
  return id;
}

/** The button of toast `t`: its action runs once, and the toast goes off the page. */
export function act(t: Toast): void {
  dismiss(t.id);
  t.action?.run();
}

export function dismiss(id: number): void {
  const i = toasts.findIndex((t) => t.id === id);
  if (i !== -1) toasts.splice(i, 1);
}
