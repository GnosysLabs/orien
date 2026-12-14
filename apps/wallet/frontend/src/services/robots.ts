import { createContext } from 'svelte';
import { Avatar, Style } from '../../../ui/vendor/dicebear/index.js';
import bottts from '../../../ui/vendor/bottts-neutral.js';

// Match ui/vendor/robot.js and the website's Full Cast preset. Keep account
// names and their rendered images scoped to the mounted Messages view.
const [useRobot, setRobot] = createContext<(name: string) => string>();
export { useRobot };

export function setupRobots() {
  const drawn = new Map<string, string>();
  const style = new Style(bottts);
  setRobot(name => {
    const seed = name.trim().toLowerCase() || 'orien';
    const cached = drawn.get(seed);
    if (cached) return cached;
    const svg = new Avatar(style, { seed, textureProbability: 100 }).toString();
    const image = 'data:image/svg+xml;utf8,' + encodeURIComponent(svg);
    if (drawn.size >= 500) drawn.delete(drawn.keys().next().value!);
    drawn.set(seed, image);
    return image;
  });
  return () => drawn.clear();
}
