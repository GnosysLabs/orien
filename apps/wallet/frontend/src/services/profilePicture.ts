import type { Label } from '../labels.ts';

export const pictureTypes = 'image/jpeg,image/png,image/gif,image/webp';

export function pictureProblem(file: File): Label | undefined {
  if (file.size > 8 << 20) return 'That picture is too big. Pick one under 8 MB.';
  if (!pictureTypes.split(',').includes(file.type)) return 'Pick a JPEG, PNG, GIF or WebP picture.';
}

export function readPicture(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result));
    reader.onerror = reader.onabort = () => reject('invalid');
    reader.readAsDataURL(file);
  });
}
