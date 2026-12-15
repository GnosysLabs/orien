# Wallet changes

Keep desktop, iPhone and Android in sync. Check both the shared frontend and the phone UI in `ui/index.html`. When changing the mobile add-ons, rebuild them with `pnpm build:v1-addons` in `frontend` and commit the generated JS and CSS with the source.

Merge every iPhone and Android change into `main`. Before packaging a phone build, fetch `origin/main` and verify the build checkout includes the current merged changes. Record the source commit alongside the build number so two builds with the same version can be distinguished.
