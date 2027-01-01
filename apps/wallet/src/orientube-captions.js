// Run only in the OrienTube playback frame. Keep the player's own control
// positions, caption offsets and larger sizes when rotated to landscape.
if (window !== window.top && location.origin === 'https://player.mediadelivery.net' && location.pathname.startsWith('/embed/')) {
  const styleCaptions = () => {
    const style = document.createElement('style');
    style.textContent = `
      @media (max-width: 600px) {
        bunny-captions-display {
          --captions-font-size: clamp(13px, 3.55vw, 16px) !important;
          --captions-background: rgba(0, 0, 0, .76);
          --cue-padding-x: .45em;
          --cue-padding-y: .2em;
        }
      }
    `;
    document.head.appendChild(style);
  };
  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', styleCaptions, { once: true });
  } else {
    styleCaptions();
  }
}
