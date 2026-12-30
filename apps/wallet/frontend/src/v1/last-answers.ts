// What Crew and OrienTube showed last on the phone, so opening them again draws
// it at once while they read again. In memory only, for one account at a time:
// the 1.x app calls OrienV1.forgetPages on sign-out and when the wallet changes.
import type { CrewList, CrewPage } from '../services/community.ts';

export interface LastAnswers { crew?: CrewPage | null; crews?: CrewList; tube?: unknown }
let owner: number | null | undefined;
let answers: LastAnswers = {};

/** A page keeps the object it opened with, so an answer that comes after the
 *  account or wallet changed never lands in the next one's. */
export function lastAnswers(viewer: number | null | undefined): LastAnswers {
  if (viewer !== owner) { owner = viewer; answers = {}; }
  return answers;
}
export function forgetPages() { owner = undefined; answers = {}; }
