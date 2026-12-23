export const postingTip = 'Sent. Please keep related points in one message.';

/** What the Market says of words written to give orders to someone's AI assistant (prompt injection). */
export const aiTrick = 'This can’t be posted because it reads like instructions meant to trick someone’s AI. Change the wording and try again.';
export const tricksAi = (error: unknown) => /meant to trick an AI/i.test(String(error));

/** Public chat and Community share one posting pause, and one answer to words meant for an AI. */
export function postingProblem(error: unknown) {
  switch (error) {
    case 'posting-repeat': return 'You already shared something similar. Please add new details to the original discussion instead.';
    case 'posting-turn': return 'Give others a chance to respond. Please wait 30 seconds or edit your earlier message.';
    case 'posting-feed': return 'Give others a chance to post. Please wait up to two minutes or reply on your previous post.';
    case 'posting-minute': return 'Public posting is paused for repeated messages. Try again in a minute.';
    case 'posting-five': return 'Public posting is paused for up to 5 minutes for repeated messages. Private chats are still available.';
    case 'posting-thirty': return 'Public posting is paused for up to 30 minutes for repeated messages. Private chats are still available.';
    case 'posting-day': return 'A moderator paused public posting for up to 24 hours. Private chats are still available.';
    case 'ai-trick': return aiTrick;
    default: return undefined;
  }
}
