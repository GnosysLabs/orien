// A synthetic 1200 × 630 OpenGraph picture for link previews in the preview.
// Words sit near every edge, so any cropping shows at a glance.
const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1200 630" width="1200" height="630">
<defs>
<radialGradient id="a" cx="30%" cy="35%" r="80%"><stop offset="0" stop-color="#5b2a6e"/><stop offset=".55" stop-color="#1d1533"/><stop offset="1" stop-color="#0a0a14"/></radialGradient>
<linearGradient id="b" x1="0" x2="1"><stop offset="0" stop-color="#f2c6e0"/><stop offset="1" stop-color="#c8c6ff"/></linearGradient>
</defs>
<rect width="1200" height="630" fill="url(#a)"/>
<path d="M0 330 C 260 250 420 420 700 300 S 1050 210 1200 280" stroke="#3fb7c9" stroke-opacity=".35" stroke-width="26" fill="none"/>
<path d="M0 380 C 300 300 480 470 760 350 S 1080 260 1200 330" stroke="#d8476e" stroke-opacity=".3" stroke-width="34" fill="none"/>
<rect x="6" y="6" width="1188" height="618" fill="none" stroke="#ffffff" stroke-opacity=".35" stroke-width="4" stroke-dasharray="14 10"/>
<text x="600" y="62" fill="#ffffff" fill-opacity=".7" font-family="Helvetica, Arial, sans-serif" font-size="30" text-anchor="middle">top edge</text>
<text x="600" y="250" fill="url(#b)" font-family="Helvetica, Arial, sans-serif" font-size="150" font-weight="700" letter-spacing="28" text-anchor="middle">ORIEN</text>
<text x="600" y="410" fill="#ffffff" font-family="Helvetica, Arial, sans-serif" font-size="58" font-weight="700" text-anchor="middle">The cryptocurrency built</text>
<text x="600" y="482" fill="#ffffff" font-family="Helvetica, Arial, sans-serif" font-size="58" font-weight="700" text-anchor="middle">for the quantum age</text>
<text x="600" y="592" fill="#ffffff" fill-opacity=".7" font-family="Helvetica, Arial, sans-serif" font-size="30" text-anchor="middle">bottom edge · 1200 × 630</text>
</svg>`;

export const ogPicture = 'data:image/svg+xml,' + encodeURIComponent(svg);
export const ogLink = {
  url: 'https://orien.network/try/',
  site: 'Orien',
  title: 'Get started: download Orien Wallet and mine ORN · Orien',
  description: 'Download Orien Wallet for Mac, Windows, Linux, iPhone or Android. Make a quantum-proof wallet, mine ORN on your computer, and send and receive in a fraction of a second.',
  image: { name: 'og-sample', width: 1200, height: 630 },
};
