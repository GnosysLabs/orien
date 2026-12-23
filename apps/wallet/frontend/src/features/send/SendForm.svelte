<script lang="ts">
  import { type Snippet } from 'svelte';
  import SendFields from './SendFields.svelte';
  import { amountProblem, type Payments, type Recipient } from '../../services/payments.ts';
  import type { Snapshot, Unit } from '../../services/wallet.ts';
  import RecipientField from './RecipientField.svelte';

  let { snapshot, payments, book, unit, lastRecipient, text = $bindable(), amount = $bindable(),
    selected = $bindable(), checked = $bindable(), notice, issue, canMax, max, review, ready, busy = false,
    disabled = false, problem, children }: {
    snapshot: Snapshot; payments: Payments; book: Map<string, Recipient>; unit: Unit;
    lastRecipient?: string; text: string; amount: string; selected?: Recipient; checked: string;
    notice?: string | null; issue?: string; canMax: boolean; max: () => void;
    review: () => void; ready: boolean; busy?: boolean; disabled?: boolean;
    problem?: string | null; children?: Snippet;
  } = $props();

  const invalid = $derived(amount.trim() && amountProblem(amount.trim(), unit));
</script>

<SendFields {unit} bind:amount {notice} {issue} {canMax} {max} {review} {ready} {busy} {disabled} {invalid} {problem} {children}>
  {#snippet destination(focusAmount)}
    <RecipientField {unit} {lastRecipient} {snapshot} {payments} {book} {focusAmount} bind:text bind:selected bind:checked/>
  {/snippet}
</SendFields>
