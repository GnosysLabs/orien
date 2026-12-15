<script lang="ts">
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import { display } from '../../preferences.svelte.ts';
  import type { Label } from '../../labels.ts';
  import { phone } from '../../platform.ts';

  let { open = $bindable(false) }: { open?: boolean } = $props();
  const { t, settings } = display();

  // Paths use the same labels as the controls. Keep the selected guide, not
  // its translated text, so changing languages also updates an open guide.
  type Guide = { group: Label; title: Label; steps: (Label | Label[])[]; note?: Label };
  const guides: Guide[] = [
    { group: 'Your wallet', title: 'Send ORN', steps: [
      ['Wallet', 'Send'],
      'Under <b>To</b>, type a name or address, pick someone under <b>Recents</b>, or click <b>Paste</b>.',
      'Type the amount, or click <b>Max</b> to send all you can after the fee.',
      'Check the recipient, amount, fee and total before approving the payment.',
      'It arrives in seconds. Save a new address as a contact from the last screen if you like.',
    ], note: 'Quit Wallet 1.x before sending from 2.0.' },
    { group: 'Your wallet', title: 'Receive ORN, SOL or USDC', steps: [
      'Select the currency at the top of the wallet.',
      ['Wallet', 'Receive'],
      'Show the QR code to the person paying you, or click <b>Copy address</b> and send it to them.',
    ], note: 'Send only SOL or USDC on Solana to the Solana address.' },
    { group: 'Your wallet', title: 'Switch wallets', steps: [
      'Click the wallet name at the top of the sidebar.',
      'Choose a wallet or search by name or address.',
    ] },
    { group: 'Your wallet', title: 'Manage wallets', steps: [
      ['Settings', 'Wallets'],
      'Create or restore a wallet, or edit its name and icon. Forgetting a wallet leaves its file on this computer.',
      'Sign in to your Orien Network account.',
      ['Wallets', 'Link wallet'],
      'Review the fee before linking your public addresses. Return here to finish linking if needed.',
    ] },
    { group: 'Your wallet', title: 'Use my other device', steps: [
      'Only copy wallets to a computer you trust.',
      ['Settings', 'Wallets', 'Use my other device'],
      ['Settings', 'Link a new device'],
      'Only send if you see the same three emoji, in the same order.',
    ] },
    { group: 'Your wallet', title: 'Payment details', steps: [
      'Select the currency at the top of the wallet.',
      ['Wallet', 'Activity', 'Filter'],
      'Choose a payment to see its details and copy the order ID or signature.',
    ] },
    { group: 'Getting ORN', title: 'Mine ORN', steps: [
      ['Mining', 'This computer'],
      'Set the <b>Processor</b> slider, or click <b>Benchmark</b> to find your computer’s sweet spot.',
      'Click <b>Start mining</b>. Each hour you earn a share of the new ORN.',
      ['Mining', 'Stop mining'],
    ] },
    { group: 'Getting ORN', title: 'Your rigs', steps: [
      'On the new computer, sign in to the same Orien Network account. No pairing code needed.',
      ['Settings', 'Edit Profile'],
      'Check the payout address before you start mining. Signing in does not copy your wallets.',
      ['Mining', 'Your rigs'],
    ] },
    { group: 'Getting ORN', title: 'Command line or HiveOS', steps: [
      ['Mining', 'Your rigs', 'Add a rig', 'Command line or HiveOS'],
      'Run this command once on the new computer to mine for the selected wallet. Keep the code private.',
    ] },
    { group: 'Getting ORN', title: 'Staking', steps: [
      ['Staking', 'Validators'],
      'Choose a validator and an amount to stake. Review the details before confirming.',
    ] },
    { group: 'Getting ORN', title: 'Exchanges', steps: [
      ['Exchanges'],
      'Choose an exchange to open its ORN trading pair in your browser.',
    ] },
    { group: 'Orien Network', title: 'Community', steps: [
      ['Community', 'What’s happening?'],
      'Write a post, add photos, a GIF or a poll, then publish it.',
      'Under a post you like, click <b>Tip</b>.',
      'Check the recipient, amount, fee and total before approving the payment.',
    ], note: "Tips are payments and can't be undone." },
    { group: 'Orien Network', title: 'Chat with everyone', steps: [
      ['Messages', 'Orien Group Chat'],
      'Anyone can read along. To write, reply or react, sign in and link a wallet.',
      ['Messages', 'New message'],
      'Enter sends a message. Shift+Enter starts a new line.',
    ], note: 'Everything in the group chat is public. Be kind.' },
    { group: 'Orien Network', title: 'Look up the network', steps: [
      ['Explorer'],
      'The figures at the top show the network right now: ORN released, the next checkpoint, miners and hashrate.',
      'Below them, click <b>Checkpoints</b>, <b>Top wallets</b> or <b>Validators</b>, and click any row to open it.',
      'To find something, type an address, a name or a checkpoint number in the search box.',
    ] },
  ];
  // iPhone: no Exchange or mining on the phone, pages under More, taps not
  // clicks. Translations keep their desktop wording until they're updated.
  const desktopOnly: Label[] = ['Exchanges', 'Mine ORN'];
  const underMore: Label[] = ['Mining', 'Staking', 'Settings'];
  const taps: Partial<Record<Label, string>> = {
    'Under <b>To</b>, type a name or address, pick someone under <b>Recents</b>, or click <b>Paste</b>.':
      'Under <b>To</b>, type a name or address, pick someone under <b>Recents</b>, or tap <b>Paste</b>.',
    'Type the amount, or click <b>Max</b> to send all you can after the fee.': 'Type the amount, or tap <b>Max</b> to send all you can after the fee.',
    'Show the QR code to the person paying you, or click <b>Copy address</b> and send it to them.':
      'Show the QR code to the person paying you, or tap <b>Copy address</b> and send it to them.',
    'Click the wallet name at the top of the sidebar.': 'Tap the wallet name at the top of the Wallet screen.',
    'Create or restore a wallet, or edit its name and icon. Forgetting a wallet leaves its file on this computer.':
      'Create or restore a wallet, or edit its name and icon. Forgetting a wallet leaves its file on this iPhone.',
    'Under a post you like, click <b>Tip</b>.': 'Under a post you like, tap <b>Tip</b>.',
    'Below them, click <b>Checkpoints</b>, <b>Top wallets</b> or <b>Validators</b>, and click any row to open it.':
      'Below them, tap <b>Checkpoints</b>, <b>Top wallets</b> or <b>Validators</b>, and tap any row to open it.',
  };
  const shown = $derived(!phone ? guides : guides.filter(g => !desktopOnly.includes(g.title)).map(g => ({
    ...g,
    note: g.note === 'Quit Wallet 1.x before sending from 2.0.' ? undefined : g.note,
    steps: g.steps.filter(step => step !== 'Enter sends a message. Shift+Enter starts a new line.')
      .map(step => Array.isArray(step) && underMore.includes(step[0]!) ? ['More' as Label, ...step] : step),
  })));
  const text = (step: Label) => phone && settings.language.startsWith('en') && taps[step] || t(step);
  let chosen = $state<Guide>();
  $effect(() => { if (!open) chosen = undefined; });
  const groups = $derived([...new Set(shown.map(g => g.group))]);
</script>

{#if chosen && open}
  <h3>{t(chosen.title)}</h3>
  <ol class="steps">
    {#each chosen.steps as step}
      <li>
        {#if Array.isArray(step)}
          <b>{step.map(t).join(' → ')}</b>
        {:else}
          {#each text(step).split(/<\/?b>/) as part, i}{#if i % 2}<b>{part}</b>{:else}{part}{/if}{/each}
        {/if}
      </li>
    {/each}
  </ol>
  {#if chosen.note}<p class="note">{t(chosen.note)}</p>{/if}
{:else}
  {#each groups as group}
    <h4>{t(group)}</h4>
    <div class="group">
      {#each shown.filter(g => g.group === group) as g}
        <button class="row" onclick={() => { chosen = g; open = true; }}><span>{t(g.title)}</span><ChevronRight size={15}/></button>
      {/each}
    </div>
  {/each}
{/if}

<style>
  h3 { font-size: 15px; font-weight: 580; margin: 0 0 14px; }
  h4 { font-size: 12px; font-weight: 560; color: var(--dim); margin: 0 0 6px; text-transform: none; }
  .group { border-top: 1px solid var(--stroke); margin: 0 calc(var(--gutter, 0px) * -1) 22px; }
  .row { display: flex; align-items: center; width: 100%; min-height: 44px; padding: 8px max(2px, var(--gutter, 0px)); border-bottom: 1px solid var(--stroke); color: var(--ink); text-align: left; }
  .row span { flex: 1; }
  .row :global(svg) { color: var(--dim); }
  .steps { list-style: none; counter-reset: s; padding: 0; margin: 0 calc(var(--gutter, 0px) * -1); border-top: 1px solid var(--stroke); }
  .steps li { counter-increment: s; position: relative; padding: 12px var(--gutter, 0px) 12px calc(var(--gutter, 0px) + 38px); line-height: 1.55; border-bottom: 1px solid var(--stroke); }
  .steps li::before { content: counter(s); position: absolute; left: var(--gutter, 0px); top: 11px; display: grid; place-items: center; width: 24px; height: 24px; border-radius: 50%; background: var(--surface); color: var(--ink); font-size: 12px; font-weight: 600; }
  .steps b { color: var(--ink); font-weight: 560; }
  .note { color: var(--dim); line-height: 1.5; margin-top: 14px; }
</style>
