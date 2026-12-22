import { errorText, Poller, type OrienExchange } from '../../services/exchange.ts';
import { parseGoal, type Goal } from '../../services/goal.ts';

/** The day's shared trades goal: read with the Exchange, and claimed once met. */
export class GoalSession {
  /** The last good answer. Undefined until the first, and with a Market that has no goal. */
  goal = $state.raw<Goal>();
  /** The Market's clock, in seconds; this computer's own may be wrong. */
  now = $state(0);
  claiming = $state(false);
  /** Rays just claimed, for the pop. */
  popped = $state.raw<{ rays: number }>();
  /** Why the last claim didn't go through. */
  problem = $state('');
  private poller: Poller;
  /** The Market's clock less this page's own, which never jumps. */
  private ahead = 0;
  /** Goes up around a claim, so a read begun before it can't undo what it says. */
  private turn = 0;
  private midnight: ReturnType<typeof setTimeout> | undefined;
  private clock: ReturnType<typeof setInterval> | undefined;
  private forget: ReturnType<typeof setTimeout> | undefined;

  constructor(private readonly service: Pick<OrienExchange, 'market' | 'claimGoal'>) {
    this.poller = new Poller(() => this.read(), undefined, () => document.hidden);
  }

  start() {
    this.tick();
    this.poller.start();
    this.clock = setInterval(this.tick, 15_000);
    if (this.goal) this.untilMidnight(this.goal);
  }
  stop() {
    this.poller.stop();
    clearInterval(this.clock);
    clearTimeout(this.midnight);
    this.popped = undefined;
    this.say('');
  }
  /** One read now, unless one is already running. */
  refresh() { return this.poller.tick(); }

  /** True once the Rays are in; otherwise `problem` says why not. */
  async claim(): Promise<boolean> {
    if (this.claiming || !this.goal?.canClaim) return false;
    this.claiming = true;
    this.say('');
    this.turn++;
    try {
      const goal = parseGoal(await this.service.claimGoal());
      if (!goal?.claimed) throw new Error('Something went wrong.');
      this.take(goal);
      this.popped = { rays: goal.reward };
      return true;
    } catch (error) {
      const text = errorText(error);
      // 'locked': the wallet was closed or changed meanwhile, and this page with it.
      if (text !== 'locked') this.say(text === 'signed-out' ? 'Sign in to claim' : text);
      return false;
    } finally {
      this.turn++;
      this.claiming = false;
      // A refusal, or an answer that got lost: see where it stands.
      if (this.problem) void this.refresh();
    }
  }

  private tick = () => { if (this.goal) this.now = performance.now() / 1000 + this.ahead; };
  private async read() {
    const turn = this.turn;
    const goal = parseGoal(await this.service.market('swaps/goal'));
    if (goal && turn === this.turn) this.take(goal);
  }
  private take(goal: Goal) {
    this.goal = goal;
    this.ahead = goal.now - performance.now() / 1000;
    this.tick();
    this.untilMidnight(goal);
  }
  /** The new day's circles, a few seconds in so not every wallet asks at once. */
  private untilMidnight(goal: Goal) {
    clearTimeout(this.midnight);
    this.midnight = setTimeout(() => { this.tick(); void this.refresh(); }, Math.max(goal.ends - this.now, 2) * 1000 + 500 + Math.random() * 2500);
  }
  private say(problem: string) {
    clearTimeout(this.forget);
    this.problem = problem;
    if (problem) this.forget = setTimeout(() => this.problem = '', 6000);
  }
}
