// Only UI copy is translated. Names, addresses and quantities never enter the dictionary.
export const labels = [
  'Photos', 'Message everyone', 'Orien Group Chat', 'You', 'Everyone', 'Find members', 'People', 'Payment request',
  'Marked as paid', 'Sent a GIF', 'Sent a picture', 'Sent a red envelope', 'message removed',
  'Replying to', 'Reply', 'Stop replying', 'Blocked', 'Banned from the group chat', 'New message',
  'Unread', 'Groups', 'Members', 'Edited', 'Search messages', 'Public', 'Direct message',
  'Checkpoints', 'Next checkpoint', 'Top wallets', 'Network hashrate', 'ORN released',
  'Miners last hour', 'Wallets holding ORN', 'Agreed by', 'Agreed',
  "Didn't answer", 'Not answering', 'Running', 'Launch validator', 'Validator', 'Not recorded',
  'An address, a name or a checkpoint number', 'Miners paid', 'ORN held', 'payments sent', 'staked',
  'The latest 500', 'This hour', 'Mining rewards', 'Fingerprints', "This checkpoint's fingerprint",
  'State after it: every account\'s balance, as one fingerprint', 'The checkpoint before it',
  'No checkpoints yet.', 'No wallets yet.', 'Nothing here yet.', "That isn't on the network yet.",
  'Your wallets', 'Search wallets', 'Your address', 'Send only SOL or USDC on Solana to this address.',
  'Wallet', 'Contacts', 'Mining', 'Staking', 'Explorer', 'Community',
  'Messages', 'Feed', 'Settings', 'Send', 'Receive', 'Confirmed', 'More', 'Total',
  'Notifications', 'Recents', 'No results', 'Open the explorer', 'Message',
  'Open', 'Close', 'Back', 'Dark', 'Light', 'Sort by', 'Not available', 'Your wallet',
  'Clear', 'Copy', 'Copied', 'Copy address', 'Currency', 'Connected to the network',
  'Order ID', 'Signature', 'All time', '7 days', '30 days', 'Saved', 'Finalized',
  'Available balance', 'Payment details', 'Search', 'Filter', 'Oldest first', 'Newest first',
  'Hourly payout', 'Network fee', 'Date', 'Apps',
  'Balance', 'Hide balance', 'Show balance', 'Tap to see every decimal',
  'Tap for the shorter balance', 'ORN staked', 'Network', 'Validators',
  'Checkpoint', 'Connected', 'Connecting', 'Catching up', 'Offline',
  'Loading…', 'Try again', 'Activity', 'All', 'Payments', 'Rewards',
  'Today', 'Yesterday', 'No payments yet', 'No rewards yet', 'Show more',
  'Sent', 'Received', 'Payment', 'Sent from another app', 'To', 'From',
  'Mining reward', "Your share of the hour's new ORN", 'Validator fees',
  "Your share of the hour's fees", 'Staking reward', 'Staked', 'Unstaking',
  'Behind a validator', 'From a validator', 'Commission set', 'Your validator',
  'Locked payment', 'Locked payment from', 'Refunded', 'A locked payment nobody claimed',
  'Unstaked', 'Back from staking', "Not in the network's history",
  'Time', 'Amount', 'Fee', 'Address', 'Theme', 'Language', 'Appearance',
  'Pearl', 'Daylight', 'Obsidian', 'Midnight', 'Aurora', 'Amethyst', 'Rosé', 'Ruby', 'Ember',
] as const;

export type Label = (typeof labels)[number];
export type Pack = {
  name: string;
  labels: Partial<Record<Label, string>>;
  behind: string;
};
