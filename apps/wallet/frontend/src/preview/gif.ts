// Synthetic GIF stand-ins for the preview: a square, a tall and a wide one.
// A dashed line runs along every edge, so bars beside a picture, or a
// crop that cuts one off, show at a glance.
function sample(width: number, height: number, label: string, from: string, to: string) {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${width} ${height}" width="${width}" height="${height}">
<defs><linearGradient id="g" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${from}"/><stop offset="1" stop-color="${to}"/></linearGradient></defs>
<rect width="${width}" height="${height}" fill="url(#g)"/>
<rect x="5" y="5" width="${width - 10}" height="${height - 10}" fill="none" stroke="#fff" stroke-opacity=".6" stroke-width="4" stroke-dasharray="12 9"/>
<text x="${width / 2}" y="${height / 2}" fill="#fff" font-family="Helvetica, Arial, sans-serif" font-size="34" font-weight="700" text-anchor="middle">${label}</text>
<text x="${width / 2}" y="${height / 2 + 34}" fill="#fff" fill-opacity=".75" font-family="Helvetica, Arial, sans-serif" font-size="20" text-anchor="middle">${width} × ${height}</text>
</svg>`;
  const url = 'data:image/svg+xml,' + encodeURIComponent(svg);
  return { id: 'sample-gif-' + label.toLowerCase(), url, preview: url, width, height };
}

export const squareGif = sample(480, 480, 'Square GIF', '#f0b35a', '#c2462f');
export const tallGif = sample(270, 480, 'Tall GIF', '#5aa7f0', '#3b2f9c');
export const wideGif = sample(480, 270, 'Wide GIF', '#59c48f', '#1f6a6e');
