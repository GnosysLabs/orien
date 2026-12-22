import type { Meme } from './meme.ts';
import de from './words/de.json' with { type: 'json' };
import es from './words/es.json' with { type: 'json' };
import fr from './words/fr.json' with { type: 'json' };
import hi from './words/hi.json' with { type: 'json' };
import id from './words/id.json' with { type: 'json' };
import ja from './words/ja.json' with { type: 'json' };
import ko from './words/ko.json' with { type: 'json' };
import nl from './words/nl.json' with { type: 'json' };
import pt from './words/pt.json' with { type: 'json' };
import ru from './words/ru.json' with { type: 'json' };
import tr from './words/tr.json' with { type: 'json' };
import vi from './words/vi.json' with { type: 'json' };
import zh from './words/zh.json' with { type: 'json' };
import zhTW from './words/zh-TW.json' with { type: 'json' };

// Reading a meme in your own language. Ready captions, scene names and hints
// were translated by hand and come with the app. What someone typed is
// translated by the Market like any post: a meme's post body is its captions,
// one a line, so its translation is too.

const ready: Record<string, Record<string, string>> = { de, es, fr, hi, id, ja, ko, nl, pt, ru, tr, vi, zh, 'zh-TW': zhTW };
const back = Object.fromEntries(Object.entries(ready).map(([lang, words]) =>
  [lang, Object.fromEntries(Object.entries(words).map(([english, word]) => [word, english]))]));

/** A ready caption, scene name or hint in one of the languages. */
export const say = (english: string, lang: string) => ready[lang]?.[english] ?? english;

/** A ready caption written in `from`, in `to`. Undefined when it isn't one. */
function known(word: string, from: string, to: string): string | undefined {
  const english = from === 'en' ? word in de ? word : undefined : back[from]?.[word];
  return english === undefined ? undefined : say(english, to);
}

type Words = Pick<Meme, 'words' | 'lang'>;
/** Whether the Market has to translate it: some of its words were typed. */
export const typed = (meme: Words, to: string) => meme.words.some(word => word.trim() && known(word, meme.lang, to) === undefined);

/** A meme's words in `to`, with the Market's `translation` of its post for what was
 *  typed, and whether they changed. Words not translated yet show as written. */
export function read(meme: Words, to: string, translation?: string | null) {
  const lines = translation?.split('\n').map(line => line.trim());
  const spoken = meme.words.filter(word => word.trim());
  const fits = lines?.length === spoken.length;
  let line = 0;
  const words = meme.words.map(word => {
    if (!word.trim()) return word;
    const given = fits ? lines![line++] : undefined;
    return known(word, meme.lang, to) ?? (given || word);
  });
  return { words, translated: words.some((word, i) => word !== meme.words[i]) };
}
