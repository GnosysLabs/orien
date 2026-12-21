export const POSTER = { width: 1280, height: 720 };

/** The largest middle part of a picture with the shape of a thumbnail. */
export function middle(width: number, height: number) {
  const scale = Math.min(width / POSTER.width, height / POSTER.height);
  const w = POSTER.width * scale, h = POSTER.height * scale;
  return { x: (width - w) / 2, y: (height - h) / 2, w, h };
}

/** A chosen picture as a 16:9 JPEG data URL, cut the way the feed will show it. */
export async function posterFrom(file: File): Promise<string> {
  if (!/^image\/(jpeg|png|webp)$/.test(file.type) || !file.size || file.size > 8 * 1024 * 1024) throw Error('invalid');
  const url = URL.createObjectURL(file);
  try {
    const image = new Image();
    image.src = url;
    await image.decode();
    const { x, y, w, h } = middle(image.naturalWidth, image.naturalHeight);
    const canvas = document.createElement('canvas');
    canvas.width = POSTER.width;
    canvas.height = POSTER.height;
    const context = canvas.getContext('2d');
    if (!context) throw Error('invalid');
    // A JPEG has no transparency.
    context.fillStyle = '#fff';
    context.fillRect(0, 0, canvas.width, canvas.height);
    context.drawImage(image, x, y, w, h, 0, 0, canvas.width, canvas.height);
    return canvas.toDataURL('image/jpeg', .9);
  } finally { URL.revokeObjectURL(url); }
}
