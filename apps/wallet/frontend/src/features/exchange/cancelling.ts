import type { Label } from '../../labels.ts';

/** Where the Cancel buttons are: first tap asks, second cancels, then the status says "Cancelling…" until it is final. Several orders can be cancelled at once. */
export interface CancelState {
  /** The order waiting for the second tap. */
  confirming?: string;
  /** The orders being cancelled right now. */
  working: string[];
  /** Orders whose cancel was accepted here, until the list says how it ended. */
  done: string[];
}

export const idle = (): CancelState => ({ working: [], done: [] });

/** The button for `id`: null once it is cancelled (the status says "Cancelled" instead). */
export function cancelButton(state: CancelState, id: string, idle: Label): { label: Label; disabled: boolean } | null {
  if (state.done.includes(id)) return null;
  if (state.working.includes(id)) return { label: 'Cancelling…', disabled: true };
  return { label: state.confirming === id ? 'Tap again to cancel' : idle, disabled: false };
}

/** `id`'s button lost focus: it asks again from the start, whatever the other orders are doing. */
export const stopAsking = (state: CancelState, id: string): CancelState =>
  state.confirming === id ? { ...state, confirming: undefined } : state;

/**
 * What the status column says for `id`, if cancelling here changed it:
 * "Cancelling…" until the list says it is cancelled (a buy order's cancel
 * on Solana takes a moment to be final), or it finished anyway.
 */
export function cancelStatus(state: CancelState, id: string, stage: string): Label | null {
  return state.done.includes(id) && stage !== 'cancelled' && stage !== 'done' ? 'Cancelling…' : null;
}

/**
 * A tap on Cancel for `id`. The first asks; the second cancels, showing
 * "Cancelling…" while it runs and after, until the list says "Cancelled". A
 * failure gives the error back and leaves the order as it was. Others may be
 * cancelled meanwhile, so each change starts from the state as it is then
 * (`get`), never as it was at the tap.
 */
export async function tapCancel(get: () => CancelState, id: string, cancel: () => Promise<unknown>, set: (next: CancelState) => void): Promise<string | null> {
  const state = get();
  if (state.working.includes(id) || state.done.includes(id)) return null;
  if (state.confirming !== id) {
    set({ ...state, confirming: id });
    return null;
  }
  set({ ...state, confirming: undefined, working: [...state.working, id] });
  const ended = () => ({ ...get(), working: get().working.filter(other => other !== id) });
  try {
    await cancel();
    set({ ...ended(), done: [...get().done, id] });
    return null;
  } catch (error) {
    set(ended());
    return error instanceof Error ? error.message : String(error);
  }
}
