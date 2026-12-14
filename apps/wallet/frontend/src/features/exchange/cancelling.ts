import type { Label } from '../../labels.ts';

/** Where a Cancel button is: first tap asks, second cancels, then it says so at once. */
export interface CancelState {
  /** The order waiting for the second tap. */
  confirming?: string;
  /** The order being cancelled right now. */
  working?: string;
  /** Orders cancelled here, before the list catches up. */
  done: string[];
}

export const idle = (): CancelState => ({ done: [] });

/** The button for `id`: null once it is cancelled (the status says "Cancelled" instead). */
export function cancelButton(state: CancelState, id: string, idle: Label): { label: Label; disabled: boolean } | null {
  if (state.done.includes(id)) return null;
  if (state.working === id) return { label: 'Cancelling…', disabled: true };
  return { label: state.confirming === id ? 'Tap again to cancel' : idle, disabled: state.working !== undefined };
}

/** What the status column says for `id`, if cancelling here changed it. */
export function cancelStatus(state: CancelState, id: string, stage: string): Label | null {
  return state.done.includes(id) && stage !== 'cancelled' ? 'Cancelled' : null;
}

/**
 * A tap on Cancel for `id`. The first asks; the second cancels, showing
 * "Cancelling…" while it runs and "Cancelled" as soon as it worked. A
 * failure gives the error back and leaves the order as it was.
 */
export async function tapCancel(state: CancelState, id: string, cancel: () => Promise<unknown>, set: (next: CancelState) => void): Promise<string | null> {
  if (state.working !== undefined) return null;
  if (state.confirming !== id) {
    set({ ...state, confirming: id });
    return null;
  }
  set({ ...state, working: id });
  try {
    await cancel();
    set({ done: [...state.done, id] });
    return null;
  } catch (error) {
    set({ done: state.done });
    return error instanceof Error ? error.message : String(error);
  }
}
