import jsQR from 'jsqr';

// Keep scans local, including in the self-contained preview. Data URLs also
// work in the desktop webview without opening the CSP to arbitrary blob URLs.
export async function scanImage(file: File) {
  if (!/^image\/(png|jpeg|webp)$/i.test(file.type) || file.size > 12 * 1024 * 1024) throw 'image';
  const image = new Image();
  image.src = await new Promise<string>((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result));
    reader.onerror = () => reject('image');
    reader.readAsDataURL(file);
  });
  await image.decode();
  const scale = Math.min(1, 1600 / Math.max(image.width, image.height));
  const canvas = document.createElement('canvas');
  const width = canvas.width = Math.round(image.width * scale);
  const height = canvas.height = Math.round(image.height * scale);
  const ctx = canvas.getContext('2d');
  if (!ctx) throw 'image';
  ctx.drawImage(image, 0, 0, width, height);
  return jsQR(ctx.getImageData(0, 0, width, height).data, width, height)?.data;
}

// Prepare before the click, so navigator.share retains the user's gesture.
// Use an integer pixel grid and preserve the four-module white margin.
export async function sharePicture(address: string, src: string, modules: number) {
  const image = new Image();
  image.src = src;
  await image.decode();
  const canvas = document.createElement('canvas');
  canvas.width = 1080;
  canvas.height = 1240;
  const ctx = canvas.getContext('2d');
  if (!ctx) return;
  ctx.fillStyle = '#161718';
  ctx.fillRect(0, 0, canvas.width, canvas.height);
  ctx.imageSmoothingEnabled = false;
  const size = modules * Math.floor(900 / modules);
  ctx.drawImage(image, Math.floor((1080 - size) / 2), Math.floor((1080 - size) / 2), size, size);
  ctx.fillStyle = '#eeeff0';
  ctx.textAlign = 'center';
  ctx.font = '600 36px system-ui';
  ctx.fillText(address.startsWith('sample-') ? 'Preview only' : 'Orien · ORN', 540, 1060);
  ctx.font = '30px ui-monospace, Menlo, monospace';
  ctx.fillText(address.slice(0, 32), 540, 1120);
  ctx.fillText(address.slice(32), 540, 1168);
  const blob = await new Promise<Blob | null>(resolve => canvas.toBlob(resolve, 'image/png'));
  return blob ? new File([blob], 'Orien address.png', { type: 'image/png' }) : undefined;
}
