const images = import.meta.glob([
  '../../../../ui/community/*.jpg', '!../../../../ui/community/swap.jpg',
], { eager: true, import: 'default' }) as Record<string, string>;

export function storyArt(kind: string) {
  return images['../../../../ui/community/' + kind + '.jpg'];
}
