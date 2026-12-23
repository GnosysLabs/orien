// Keep the desktop wallet's truncation rules. A sub-ORN amount must
// never disappear into a displayed zero, even at one billionth of an ORN.
export function formatAmount(text: string, expanded: boolean): string {
  const match = /^(-?[\d,]+)(?:\.(\d+))?$/.exec(text);
  if (!match) return text;
  const whole = match[1]!;
  const fraction = (match[2] ?? '').padEnd(2, '0');
  if (expanded) return whole + '.' + fraction;
  if (/[1-9]/.test(whole)) return whole + '.' + fraction.slice(0, 2);

  const first = fraction.search(/[1-9]/);
  const digits = fraction.slice(0, Math.max(2, first + 2)).replace(/(\d{2,}?)0+$/, '$1');
  return whole + '.' + digits;
}

/** The same for a figure beside the balance: a whole amount without its zeros. */
export const briefAmount = (text: string, expanded = false) => expanded ? formatAmount(text, true) : formatAmount(text, false).replace(/\.00$/, '');
