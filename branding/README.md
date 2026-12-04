# Logo slot

`icon.svg` is this app's launcher and title-bar icon: a near-black ink rounded square, logo F's smooth jade-to-cobalt
(`#00C8A0` to `#0A5FD0`) loop ring with a magenta (`#FF1070`) stripe, and three linked nodes in a triangle (yellow
`#FFE600` and magenta) in the centre. Replace it and run `scripts/branding/apply-icon.sh`.

- Desktop: the title bar draws `icon.svg` (embedded at build time) before the window title.
- Android: `scripts/branding/apply-icon.sh` renders the legacy launcher plates from `icon.svg` and the adaptive-icon
  foreground from `icon-foreground.svg` (ring and glyph on a transparent field, scaled into the safe zone). The
  background layer is ink (`#0A0D14`).

The shared brand mark is `logo-white.svg` and `logo-black.svg` (a note in the ring). The collab app has no Linux packages
yet; when it does, they install `icon.svg`. Each SongNotes app keeps its own `branding/icon.svg`; the theme sync script
does not copy icons.
