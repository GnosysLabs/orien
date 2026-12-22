export type Decision = 'keep' | 'hide' | 'delete';
/** Something a moderator decides about: a video, or a comment under it. */
export type ReviewItem = {
  video: { id: string; title: string; creator: string; created: number; seconds: number | null; poster: string | null;
    state: 'ready' | 'held'; mine: false; views?: number };
  /** Why it's hidden: the checker's reasons, or what the moderator wrote. */
  held: string | null; takenDown: boolean;
  comment: { id: number; name: string; body: string } | null;
  reports: { by: string | null; reason: string; created: number }[];
};
export type Decide = (item: ReviewItem, decision: Decision) => void;
