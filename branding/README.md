# Logo slot

`icon.svg` is the one icon every target uses. Replace it with the chosen logo and run `scripts/branding/apply-icon.sh`.

- Desktop: the title bar draws `icon.svg` (embedded at build time) before the window title.
- Android: `scripts/branding/apply-icon.sh` renders the launcher icons (`app/android/app/src/main/res/mipmap-*/ic_launcher.png`) from it.

The working logo is a loop ring with a note in the centre, in two variants for Michael to pick from: `logo-white.svg` (white note,
jade-to-cobalt ring, on ink; the current `icon.svg`) and `logo-black.svg` (black ring and note on the jade-to-cobalt gradient).
The colours are the theme tokens in `vendor/songnotes-theme` (a copy from the drum machine repo, whose `branding/` has the same
files). The collab app has no Linux packages yet; when it does, they install `icon.svg`.
