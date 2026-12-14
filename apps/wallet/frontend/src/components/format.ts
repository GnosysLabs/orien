/**
 * An ORN amount as a person reads it: thousands separators, at most four
 * decimals with trailing zeros trimmed. A balance under one keeps up to six so
 * a small amount never shows as 0. The full-precision value stays in `title`
 * attributes and in the review step.
 */
export function ornText(value: string | null | undefined): string {
  if (!value) return '—';
  const match = /^(-?)([\d,]+)(?:\.(\d+))?$/.exec(value.trim());
  if (!match) return value;
  const [, sign = '', digits = '0', fraction = ''] = match;
  const whole = digits.replace(/,/g, '').replace(/^0+(?=\d)/, '');
  const grouped = whole.replace(/\B(?=(\d{3})+(?!\d))/g, ',');
  const keep = whole === '0' ? 6 : 4;
  const trimmed = fraction.slice(0, keep).replace(/0+$/, '');
  return sign + grouped + (trimmed ? '.' + trimmed : '');
}

/** Short, recognisable form of a long address: first 6 and last 4. */
export function shortAddress(value: string): string {
  return value.length > 14 ? value.slice(0, 6) + '…' + value.slice(-4) : value;
}
