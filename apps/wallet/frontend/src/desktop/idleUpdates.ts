// Launch is the only exception to the ten-minute wait, and only if the
// wallet is still untouched when the signed download finishes.
const minute = 60_000;
const idleDelay = 10 * minute;

export function updateSchedule(now: () => number, busy: () => boolean,
  prepare: () => Promise<boolean>, install: () => Promise<void>) {
  let lastInput = now();
  let nextCheck = lastInput;
  let launch = true;
  let checkedIdle = false;
  let pending = false;
  let running = false;
  let stopped = false;
  const input = () => { lastInput = now(); launch = false; checkedIdle = false; };
  async function tick() {
    if (running || stopped) return;
    running = true;
    try {
      // Catch releases published since launch as soon as Wallet goes idle.
      const idle = now() - lastInput >= idleDelay;
      if (now() >= nextCheck || (idle && !pending && !checkedIdle)) {
        checkedIdle = idle;
        pending = await prepare();
        nextCheck = now() + 60 * minute;
      }
      if (!pending || stopped || (!launch && now() - lastInput < idleDelay) || busy()) return;
      await install();
    } catch {
      // Network unavailable or a manual update in progress. Never bypass
      // the idle check on a retry.
      nextCheck = now() + minute;
    } finally {
      launch = false;
      running = false;
    }
  }
  return { tick, input, stop: () => { stopped = true; } };
}

export function watchUpdates(invoke: <T>(command: string) => Promise<T>, busy: () => boolean) {
  const edited = new WeakSet<Element>();
  const schedule = updateSchedule(() => performance.now(), () => {
    if (busy() || document.querySelector('dialog[open], [aria-modal="true"], [role="alertdialog"]')) return true;
    // Do not record values or treat prefilled settings as unsaved drafts.
    return [...document.querySelectorAll<HTMLInputElement | HTMLTextAreaElement>('input, textarea')]
      .some(el => edited.has(el) && el.getClientRects().length && el.value.trim());
  }, () => invoke<boolean>('prepare_update'), () => invoke<void>('install_ready_update'));
  const activity = (event: Event) => {
    if (!event.isTrusted) return;
    schedule.input();
    if (event.type === 'input' && event.target instanceof Element &&
        event.target.matches('textarea, input:not([type=range],[type=checkbox],[type=radio],[type=color])')) {
      edited.add(event.target);
    }
  };
  const inputs = ['pointerdown', 'pointermove', 'keydown', 'wheel', 'touchstart', 'input'];
  for (const kind of inputs) document.addEventListener(kind, activity, { capture: true, passive: true });
  window.addEventListener('focus', activity);
  void schedule.tick();
  const timer = setInterval(schedule.tick, minute);
  return () => {
    schedule.stop();
    clearInterval(timer);
    window.removeEventListener('focus', activity);
    for (const kind of inputs) document.removeEventListener(kind, activity, true);
  };
}
