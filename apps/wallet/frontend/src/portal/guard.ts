// A recovery phrase never leaves the page in a post or a message: the same check the app makes.
let words = new Set<string>();
export function learn(list: string) { words = new Set(list.split(/\s+/).filter(Boolean)); }

export function guard(text: string) {
  let run = 0;
  for (const word of text.split(/[^A-Za-z]+/).filter(Boolean)) {
    run = words.has(word.toLowerCase()) ? run + 1 : 0;
    if (run >= 12) throw 'recovery';
  }
}
export function check(text: string, limit: number) {
  if (!text || [...text].length > limit || /[^\P{Cc}\n]/u.test(text)) throw 'invalid';
  guard(text);
}
