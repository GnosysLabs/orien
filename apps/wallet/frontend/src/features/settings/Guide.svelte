<script lang="ts">
  import ChevronRight from '@lucide/svelte/icons/chevron-right';

  let { open = $bindable(false) }: { open?: boolean } = $props();
  type G = { group: string; title: string; steps: string[]; note?: string };
  const guides: G[] = [
    { group: 'Your wallet', title: 'Send ORN', steps: [
      'Click <b>Send</b> in the sidebar, or <b>Send</b> on a contact or a payment.',
      'Type an address, pick a recent recipient or one of your wallets, paste, or choose a QR image.',
      'Type the amount, or click <b>Max</b> to send all you can after the fee.',
      'Check the recipient, amount, fee and total on <b>Review</b>, then confirm with Touch ID.',
      'It arrives in seconds. Save a new address as a contact from the receipt if you like.',
    ], note: 'Quit Wallet 1.x before sending from 2.0, so only one app signs for this wallet.' },
    { group: 'Your wallet', title: 'Receive ORN, SOL or USDC', steps: [
      'Choose ORN, SOL or USDC in the tabs at the top.',
      'Click <b>Receive</b>.',
      'Show the QR code, or click <b>Copy</b> or <b>Share</b> and send the address to the person paying you.',
    ], note: 'Send only SOL or USDC on Solana to the Solana address.' },
    { group: 'Your wallet', title: 'Switch wallets', steps: [
      'Click the wallet’s name at the top of the sidebar.',
      'Pick another wallet. With more than four, search by name or address.',
    ] },
    { group: 'Your wallet', title: 'Manage and verify wallets', steps: [
      'Open the wallet switcher and choose <b>Manage wallets</b>, or go to <b>Settings → Wallets</b>.',
      'Create or restore a wallet, or edit a wallet’s name and icon. Forgetting a wallet leaves its file on this Mac.',
      'To link both public addresses, sign in to Orien Network and click <b>Verify wallet</b>. Review the ORN payment and fee, then approve on your Mac.',
      'If you leave before Solana verification finishes, return and choose <b>Finish verification</b>.',
    ] },
    { group: 'Your wallet', title: 'Find a payment', steps: [
      'Open <b>Wallet</b> and choose the currency at the top.',
      'Under <b>Activity</b>, filter by direction, type or date.',
      'Click a payment to see its details, and copy the order ID or signature.',
    ] },
    { group: 'Getting ORN', title: 'Mine ORN', steps: [
      'Click <b>Mining</b> in the sidebar.',
      'Check the payout wallet and how many processors to use, or click <b>Benchmark</b> to find your computer’s sweet spot.',
      'Click <b>Start mining</b>. Each hour you earn a share of the new ORN.',
      'Mining keeps going while the app is locked. Click <b>Stop mining</b> to end it.',
    ] },
    { group: 'Getting ORN', title: 'See all your machines mining', steps: [
      'Sign in to Orien Network under <b>Settings → Edit Profile</b>. Every computer signed in to the same account joins the list.',
      'In <b>Mining</b>, open <b>Your rigs</b>.',
      'Click <b>Add a rig</b> for the pairing code and the command to run on a server or HiveOS rig.',
    ] },
    { group: 'Getting ORN', title: 'Stake ORN', steps: [
      'Click <b>Staking</b> in the sidebar, then <b>Validators</b>.',
      'Pick a validator and the amount to stake behind it.',
      'Review and confirm. You earn a share of each hour’s fees and new ORN.',
    ] },
    { group: 'Getting ORN', title: 'Find an exchange', steps: [
      'Click <b>Exchanges</b> in the sidebar.',
      'Click <b>Open</b> beside an exchange to view its ORN trading pair in your browser.',
    ] },
    { group: 'Orien Network', title: 'Post and tip in Community', steps: [
      'Click <b>Community</b> in the sidebar.',
      'Write in <b>What’s happening?</b>, add photos, a GIF or a poll, and click <b>Post</b>.',
      'Under a post you like, click <b>Tip</b>, pick an amount and confirm.',
    ], note: 'Posting and tipping need a linked wallet. Tips are payments and can’t be undone.' },
    { group: 'Orien Network', title: 'Chat with everyone', steps: [
      'Click <b>Messages</b> in the sidebar. The public room is at the top.',
      'Start a direct chat from the member search, or open a contact.',
      'Enter sends, Shift+Enter adds a line.',
    ], note: 'Everything in the public room is public. Be kind.' },
    { group: 'Orien Network', title: 'Look up the network', steps: [
      'Click <b>Explorer</b> in the sidebar.',
      'The overview shows the network right now. Click any checkpoint, wallet or validator to open it.',
      'Use the search field in <b>Explorer</b> to find an address or checkpoint number.',
    ] },
  ];
  let chosen = $state<G>();
  $effect(() => { if (!open) chosen = undefined; });
  const groups = [...new Set(guides.map(g => g.group))];
</script>

{#if chosen && open}
  <h3>{chosen.title}</h3>
  <ol class="steps">{#each chosen.steps as step}<li>{@html step}</li>{/each}</ol>
  {#if chosen.note}<p class="note">{chosen.note}</p>{/if}
{:else}
  {#each groups as group}
    <h4>{group}</h4>
    <div class="group">
      {#each guides.filter(g => g.group === group) as g}
        <button class="row" onclick={() => { chosen = g; open = true; }}><span>{g.title}</span><ChevronRight size={15}/></button>
      {/each}
    </div>
  {/each}
{/if}

<style>
  h3 { font-size: 15px; font-weight: 580; margin: 0 0 14px; }
  h4 { font-size: 12px; font-weight: 560; color: var(--dim); margin: 0 0 6px; text-transform: none; }
  .group { border-top: 1px solid var(--stroke); margin-bottom: 22px; }
  .row { display: flex; align-items: center; width: 100%; min-height: 44px; padding: 8px 2px; border-bottom: 1px solid var(--stroke); color: var(--ink); text-align: left; }
  .row span { flex: 1; }
  .row :global(svg) { color: var(--dim); }
  .steps { list-style: none; counter-reset: s; padding: 0; margin: 0; border-top: 1px solid var(--stroke); }
  .steps li { counter-increment: s; position: relative; padding: 12px 0 12px 38px; line-height: 1.55; border-bottom: 1px solid var(--stroke); }
  .steps li::before { content: counter(s); position: absolute; left: 0; top: 11px; display: grid; place-items: center; width: 24px; height: 24px; border-radius: 50%; background: var(--surface); color: var(--ink); font-size: 12px; font-weight: 600; }
  .steps :global(b) { color: var(--ink); font-weight: 560; }
  .note { color: var(--dim); line-height: 1.5; margin-top: 14px; }
</style>
