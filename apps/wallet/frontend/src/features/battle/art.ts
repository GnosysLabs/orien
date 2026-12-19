// Small line drawings of the part each card comes from, in a 60 × 40 box,
// drawn in the card's class colour (currentColor). Keyed by part and variant.

const S = 'fill="none" stroke="currentColor" stroke-width="3" stroke-linecap="round" stroke-linejoin="round"';
export const PART_ART: Record<string, string> = {
  'ears-none': `<g ${S}><path d="M8 26c14-10 30-14 46-12M14 34c12-6 24-9 36-8M18 16c8-4 18-6 26-5"/></g>`,
  'ears-cat': `<g ${S}><path d="M12 34L18 8l12 18M48 34L42 8 30 26" fill="currentColor" fill-opacity=".25"/></g>`,
  'ears-bunny': `<g ${S} fill="currentColor" fill-opacity=".25"><ellipse cx="22" cy="20" rx="6" ry="16" transform="rotate(-10 22 20)"/><ellipse cx="38" cy="20" rx="6" ry="16" transform="rotate(10 38 20)"/></g>`,
  'ears-antenna': `<g ${S}><path d="M24 36L18 12M36 36l6-24"/><circle cx="18" cy="9" r="4" fill="currentColor"/><circle cx="42" cy="9" r="4" fill="currentColor"/></g>`,
  'ears-horns': `<g ${S} fill="currentColor" fill-opacity=".25"><path d="M20 36C10 30 8 16 14 6c2 10 8 16 14 20zM40 36c10-6 12-20 6-30-2 10-8 16-14 20z"/></g>`,
  'ears-sprout': `<g ${S}><path d="M30 38V18"/><path d="M30 20C22 8 10 10 8 14c6 6 14 8 22 6zM30 18c6-10 18-12 22-8-4 6-14 10-22 8z" fill="currentColor" fill-opacity=".3"/></g>`,
  'ears-flame': `<g ${S} fill="currentColor" fill-opacity=".3"><path d="M30 37c-9 0-14-6-12-14 1-6 6-8 6-16 6 4 8 8 8 12 2-2 3-4 3-7 5 5 7 10 6 15-1 6-5 10-11 10z"/></g>`,
  'ears-rays': `<g ${S}><path d="M14 36a16 16 0 0 1 32 0" fill="currentColor" fill-opacity=".3"/><path d="M30 14V5M18 19l-5-6M42 19l5-6M10 29l-7-3M50 29l7-3"/></g>`,
  'mouth-smile': `<g ${S}><path d="M12 14c6 16 30 16 36 0"/></g>`,
  'mouth-cat': `<g ${S}><path d="M10 16c4 10 12 10 20 0 8 10 16 10 20 0"/></g>`,
  'mouth-o': `<g ${S}><ellipse cx="30" cy="20" rx="9" ry="11" fill="currentColor" fill-opacity=".25"/></g>`,
  'mouth-fang': `<g ${S}><path d="M10 14c6 12 34 12 40 0"/><path d="M22 19l3 9 3-8" fill="currentColor"/></g>`,
  'tail-none': `<g ${S}><path d="M40 30a12 12 0 1 1-6-20 7 7 0 1 1-4 12"/></g>`,
  'tail-wisp': `<g ${S}><path d="M6 26c8-12 16 6 24-6s16 6 24-8"/><path d="M14 34c6-6 12 2 18-4" opacity=".55"/></g>`,
  'tail-comet': `<g ${S}><circle cx="44" cy="14" r="7" fill="currentColor" fill-opacity=".4"/><path d="M38 18L6 34M40 22L14 38M36 12L10 22"/></g>`,
  'tail-fluffy': `<g ${S} fill="currentColor" fill-opacity=".25"><path d="M16 34a8 8 0 0 1-2-16 10 10 0 0 1 18-6 9 9 0 0 1 16 6 8 8 0 0 1-2 16z"/></g>`,
  'tail-leaf': `<g ${S}><path d="M8 34C10 14 30 4 54 6c-2 22-20 32-46 28z" fill="currentColor" fill-opacity=".25"/><path d="M8 34L40 14"/></g>`,
  'tail-ring': `<g ${S}><ellipse cx="30" cy="22" rx="24" ry="9"/><circle cx="30" cy="22" r="7" fill="currentColor" fill-opacity=".3"/></g>`,
  'mark-none': `<g ${S}><circle cx="30" cy="20" r="13" fill="currentColor" fill-opacity=".18" stroke-opacity=".4"/><path d="M30 10v20M20 20h20M24 14l12 12M36 14L24 26" stroke-width="2"/></g>`,
  'mark-spots': `<g fill="currentColor"><circle cx="18" cy="14" r="6"/><circle cx="38" cy="10" r="4"/><circle cx="32" cy="28" r="7" opacity=".7"/><circle cx="48" cy="26" r="4" opacity=".8"/><circle cx="12" cy="30" r="3"/></g>`,
  'mark-belly': `<g ${S}><ellipse cx="30" cy="22" rx="18" ry="14" fill="currentColor" fill-opacity=".25"/><path d="M22 20c4 4 12 4 16 0" opacity=".6"/></g>`,
  'mark-stripes': `<g ${S}><path d="M8 10c8 4 8 16 0 22M22 6c8 6 8 22 0 30M38 6c-8 6-8 22 0 30M52 10c-8 4-8 16 0 22"/></g>`,
  'mark-freckles': `<g fill="currentColor"><circle cx="14" cy="18" r="2.4"/><circle cx="20" cy="24" r="2.4"/><circle cx="12" cy="26" r="2.4"/><circle cx="46" cy="18" r="2.4"/><circle cx="40" cy="24" r="2.4"/><circle cx="48" cy="26" r="2.4"/><path d="M30 8l2 5 5 1-5 2-2 5-2-5-5-2 5-1z" opacity=".8"/></g>`,
};
