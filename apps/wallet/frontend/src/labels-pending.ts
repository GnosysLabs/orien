// Copy that is in the app but not yet in the 14 language packs. scripts/packs.ts refuses a pack that
// lacks any key of `labels` (and vite reads the packs when it starts), so a new key waits here: t() and
// format() accept it and show its English. Once every pack has it, move it into `labels` in labels.ts
// and leave this list empty.
export const pending = [] as const;
