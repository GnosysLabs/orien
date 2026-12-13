# Rays on macOS

Run `apps/wallet/tools/rays-offline/build.sh --hot` from the checkout root on
Apple Silicon. The app goes in `apps/wallet/target` unless you provide a
destination directory after the flag. Open **Orien Wallet Rays Hot Reload**
once and leave it open. No terminal or HTTP server needs to stay running.

The **OFFLINE · HOT** badge identifies the development copy. It reads this
checkout's `apps/wallet/ui/` directly, with a read-only sandbox exception.
Keep the checkout in place and only run code you trust. The separate local
Market uses fictional accounts. Reset or quit to discard test activity.

- Save a change inside the main style block in `ui/index.html` to update the
  running view. The watcher checks for saves every 350 ms.
- Markup, JavaScript and other UI asset changes reload the webview. The app
  keeps the active account, posts and Rays and restores the feed or group
  chat with its main text drafts. Open menus and dialogs can close.
- Hover over **PAUSED** to see a source or offline adapter error. Correct the
  file and save again. If you change a startup line that the adapter depends
  on, update `prepare.py` and rebuild.
- Changes to Rust, this tool directory, the checkout path or entitlements
  need a new build. Choose a fresh destination directory for it.

Omit `--hot` for the standalone offline copy with embedded assets. Neither
mode changes the shipping wallet.
