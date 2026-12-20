import type { Review } from './collections.ts';

// Decode private JPEGs in memory before display. Fall back to the alternate crop.
export async function readPoster(item: Review, piece: number, name: string, signal?: AbortSignal): Promise<string | undefined> {
  for (const variant of [name, name === 'still.jpg' ? 'wide.jpg' : 'still.jpg']) {
    try {
      const data = await item.read(piece, variant);
      if (signal?.aborted) return;
      const bytes = data instanceof ArrayBuffer ? data : new Uint8Array(data);
      const image = new Image();
      image.src = await new Promise<string>((resolve, reject) => {
        const reader = new FileReader();
        reader.onload = () => resolve(reader.result as string);
        reader.onerror = () => reject(reader.error);
        reader.readAsDataURL(new Blob([bytes], { type: 'image/jpeg' }));
      });
      await image.decode();
      return signal?.aborted ? undefined : image.src;
    } catch {
      if (signal?.aborted) return;
    }
  }
}
