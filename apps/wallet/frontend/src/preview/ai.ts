import type { AiClient, AiState, Ask, AskHost } from '../services/ai.ts';

const ago = (minutes: number) => Math.floor(Date.now() / 1000) - minutes * 60;

// Sample data for Settings → Connect your AI. Nothing here reaches an AI app, an order or a post.
// ?ai=none|stopped|approve|unavailable|ask|guarded opens it in another state; ?ask=buy|sell|buy-now|sell-now|reprice|cancel|post|reply|quote|repost|react|delete|video|list|list-posts asks.
export function sampleAi(kind: string | null): AiClient {
  const none = kind === 'none';
  let state: AiState = {
    available: kind !== 'unavailable', running: kind !== 'stopped', needsApproval: kind === 'approve',
    trade: none ? 'off' : kind === 'ask' ? 'ask' : 'on', guarded: kind === 'guarded', community: !none,
    solDay: '0.2', ornDay: '1,000', solUsed: none ? '0' : '0.05', ornUsed: none ? '0' : '620',
    wallet: { name: 'Main wallet', address: 'sample-main-only' },
    apps: [
      { id: 'claude', name: 'Claude', note: 'Claude app and Claude Code', found: true, connected: !none, lastSeen: none ? null : ago(4) },
      { id: 'codex', name: 'Codex', note: 'Codex and the ChatGPT app', found: true, connected: !none, lastSeen: null },
      { id: 'cursor', name: 'Cursor', found: false, connected: false, lastSeen: null },
      { id: 'vscode', name: 'VS Code', note: 'VS Code and Copilot CLI', found: true, connected: false, lastSeen: null },
      { id: 'antigravity', name: 'Antigravity', found: false, connected: false, lastSeen: null },
      { id: 'gemini', name: 'Gemini CLI', found: false, connected: false, lastSeen: null },
      { id: 'windsurf', name: 'Windsurf', note: 'Windsurf and Devin Desktop', found: false, connected: false, lastSeen: null },
      { id: 'lmstudio', name: 'LM Studio', found: false, connected: false, lastSeen: null },
    ],
    line: { command: '/Applications/Orien Wallet.app/Contents/MacOS/orien-wallet', args: ['--mcp', 'other'] },
    log: none ? [] : [
      { at: ago(4), app: 'claude', ok: true, act: { kind: 'reprice', side: 'sell', orn: '620', was: '0.0041', price: '0.00395' } },
      { at: ago(26), app: 'claude', ok: true, act: { kind: 'sell_order', orn: '620', sol: '2.542', price: '0.0041' } },
      { at: ago(58), app: 'claude', ok: true, act: { kind: 'buy_now', orn: '25', sol: '0.0985' } },
      { at: ago(72), app: 'claude', ok: true, act: { kind: 'reply', name: 'Mira', text: 'Congrats on the first checkpoint! What are you mining with?' } },
      { at: ago(73), app: 'claude', ok: true, act: { kind: 'react', name: 'Mira', emoji: '🎉' } },
      { at: ago(130), app: 'claude', ok: false, why: 'That would go over your limit of 0.2 SOL in 24 hours.', act: { kind: 'buy_order', orn: '200', sol: '0.74', price: '0.0037' } },
      { at: ago(135), app: 'claude', ok: true, act: { kind: 'buy_order', orn: '13.5', sol: '0.05', price: '0.0037' } },
      { at: ago(60 * 5), app: 'claude', ok: false, why: 'You didn’t allow it.', act: { kind: 'cancel', side: 'sell', orn: '500', sol: '2.05', price: '0.0041' } },
      { at: ago(60 * 26), app: 'claude', ok: true, act: { kind: 'upload_video', text: 'My first month of mining, in two minutes' } },
      { at: ago(60 * 27), app: 'claude', ok: true, act: { kind: 'cancel', side: 'buy', orn: '500', sol: '1.825', price: '0.00365' } },
    ],
  };
  const wait = (ms: number) => new Promise(done => setTimeout(done, ms));
  return {
    async request(request) {
      switch (request.kind) {
        case 'connect': case 'disconnect': {
          await wait(500);
          const connected = request.kind === 'connect';
          // The one set up by hand is only listed while it is connected.
          const apps = state.apps.filter(app => app.id !== 'other');
          state = { ...state, apps: request.app !== 'other' ? state.apps.map(app => app.id === request.app ? { ...app, connected, lastSeen: null } : app)
            : connected ? [...apps, { id: 'other', name: 'Another app', found: true, connected, lastSeen: null }] : apps };
          break;
        }
        case 'allow': {
          const { trade, solDay, ornDay } = request;
          // As long as a fingerprint takes.
          if (trade !== 'off' && (trade !== state.trade || solDay !== state.solDay || ornDay !== state.ornDay || state.needsApproval)) await wait(1400);
          state = { ...state, trade, solDay, ornDay, needsApproval: false,
            guarded: state.guarded && trade === 'on' && state.trade === 'on' };
          break;
        }
        case 'community': state = { ...state, community: request.on }; break;
        case 'reset': await wait(1400); state = { ...state, guarded: false }; break;
        case 'stop': case 'start': state = { ...state, running: request.kind === 'start' }; break;
        case 'state': break;
      }
      return state;
    },
  };
}

const asks: Record<string, Ask['acts'][number]> = {
  buy: { kind: 'buy_order', orn: '13.5', sol: '0.05', price: '0.0037' },
  sell: { kind: 'sell_order', orn: '620', sol: '2.542', price: '0.0041' },
  'buy-now': { kind: 'buy_now', orn: '100', sol: '0.405', price: '0.00405' },
  'sell-now': { kind: 'sell_now', orn: '100', sol: '0.38', price: '0.0038' },
  reprice: { kind: 'reprice', side: 'sell', orn: '620', was: '0.0041', price: '0.00395' },
  cancel: { kind: 'cancel', side: 'buy', orn: '500', sol: '1.825', price: '0.00365' },
  post: { kind: 'post', pictures: 2, files: ['/Users/sam/Pictures/Mining/two-rigs-under-the-desk.jpg', '/Users/sam/Pictures/Mining/first-month.png'], text: 'First month of mining done.\n\nTwo small rigs under the desk, 41 ORN so far, and a much warmer room. Happy to answer questions if you are thinking about starting.' },
  reply: { kind: 'reply', name: 'Mira', text: 'Congrats on the first checkpoint! What are you mining with?' },
  quote: { kind: 'quote', name: 'Mira', text: 'This is the setup I used too. Quiet and cheap.' },
  repost: { kind: 'repost', name: 'Mira' },
  react: { kind: 'react', name: 'Mira', emoji: '🎉' },
  delete: { kind: 'delete_post', text: 'Anyone else seeing slow shares tonight?' },
  video: { kind: 'upload_video', text: 'My first month of mining, in two minutes', files: ['/Users/sam/Movies/Mining/first-month-final.mp4'] },
};
const lists: Record<string, Ask['acts']> = {
  list: [
    { kind: 'cancel', side: 'buy', orn: '20', sol: '0.066', price: '0.0033' },
    { kind: 'reprice', side: 'buy', orn: '15', sol: '0.0576', was: '0.0035', price: '0.00384' },
    { kind: 'reprice', side: 'sell', orn: '120', sol: '0.4944', was: '0.0044', price: '0.00412' },
    { kind: 'buy_order', orn: '12', sol: '0.0468', price: '0.0039' },
    { kind: 'buy_order', orn: '20', sol: '0.076', price: '0.0038' },
    { kind: 'sell_order', orn: '80', sol: '0.336', price: '0.0042' },
  ],
  'list-replies': [
    asks.reply!,
    { kind: 'reply', name: 'Tomas', text: 'Same here since the update. Restarting the miner fixed it for me, and my shares came back within a few minutes.' },
    { kind: 'reply', name: 'Priya', text: 'Welcome! Start with the slider at half and see how warm it gets.' },
    { kind: 'reply', name: 'Leo', text: 'Great guide, thank you for writing it all down.' },
  ],
  'list-posts': [asks.reply!, asks.post!, asks.repost!, asks['buy-now']!],
};
/** ?ask=buy asks once; ?ask=buy,cancel asks one after the other; ?ask=list asks for six changes at once. */
export function sampleAsk(names: string | null): AskHost | undefined {
  let waiting: Ask[] = (names ?? '').split(',').flatMap((name, i) => {
    const acts = lists[name] ?? (asks[name] && [asks[name]]);
    return acts ? [{ id: i + 1, app: 'Claude', acts }] : [];
  });
  if (!waiting.length) return;
  return {
    next: async after => waiting.find(item => item.id > after) ?? new Promise(() => {}),
    open: async () => waiting.map(item => item.id),
    async answer(id) { waiting = waiting.filter(item => item.id !== id); },
  };
}
