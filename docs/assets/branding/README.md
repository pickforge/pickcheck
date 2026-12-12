# PickCheck brand assets

Brand v3 (**Marble and Ember — Plate**) dark-only artwork for PickCheck, part of Pickforge Studio. Every editorial SVG is a frameless `#0A0A0B` monograph plate (`1280u` wide, square corners, zero outer card borders, 100% outlined typography `<path>`s, unified `3u` Bayer 4×4 RLE dither lattice, and strictly one ember locus per image).

| File | Use |
| --- | --- |
| `pickcheck-mark-128.svg` | Canonical solid twin-pan balance scales marble mark (`#E9E6DF` marble + `#FF7A1A` ember on 48-unit grid, scaled to `128 × 128`, for sizes `< 64 px`). |
| `pickcheck-mark-dither.svg`, `pickcheck-mark-dither-256.png` | 1-bit Bayer 4×4 dithered twin-pan balance mark (`37 × 37` logical grid for `3u` pitch `111u` renders `>= 64 px`). |
| `pickcheck-mark-mono.svg` | Monochrome mark for single-color print. |
| `pickcheck-mark-512.png`, `pickcheck-mark-raster.png` | 512 px raster mark for surfaces that cannot use SVG. |
| `pickcheck-favicon.svg`, `pickcheck-favicon-{16,32}.png`, `pickcheck-favicon.ico` | Favicon source and fallbacks on `#0A0A0B`. |
| `pickcheck-app-icon.svg`, `pickcheck-app-icon-{32,64,128,256,512,1024}.png` | App icon tile on `#0A0A0B` for avatars and package listings. |
| `pickcheck-athena-bust.svg`, `pickcheck-athena-bust.png` | Standalone Athena 1-bit Bayer 4×4 dithered marble bust (`idle`, zero ember, `360 × 432` at `3u` pitch; original generated art, no photographs). |
| `pickcheck-wordmark.svg`, `pickcheck-wordmark.png` | Frameless wordmark plate (outlined Geist Mono + GFS Didot). |
| `pickcheck-lockup-horizontal.svg`, `pickcheck-lockup-horizontal.png` | README Hero plate (`1280 × 640`): off-bleed `idle` Athena (zero ember), outlined `152u` GFS Didot title, one-sentence Geist pitch, and `56u` solid Scales seal as the sole ember locus. |
| `pickcheck-lockup-stacked.svg`, `pickcheck-lockup-stacked.png` | Frameless stacked lockup plate (`480 × 380`) with `111u` dithered scales and outlined GFS Didot. |
| `pickcheck-stop-hook-mock.svg` | README Diptych plate (`1280 × 800`): Athena in `needs-you` state (`360 × 432` at `3u` pitch) facing a `720 × 450` `#E9E6DF` marble page of real code (`authenticate`) in `#0A0A0B` Geist Mono `20u`, with wall-label captions underneath. |
| `pickcheck-og-image.svg`, `pickcheck-og-image.png` | Social card plate (`1200 × 630`) in the same frameless Plate grammar. |
| `pickforge-studio-footer.svg` | Shared Pickforge Studio Colophon plate (`1280 × 280`): centered `111u` dithered Lasca, outlined `48u` GFS Didot `Pickforge Studio`, and calm mono index. |

## Production rules

- **Frameless plates:** Square corners on `#0A0A0B` ground with zero outer card borders, zero widget chrome, and zero filler taglines.
- **Typography floors (`1280u` plates):** Outlined `GFS Didot` `>= 44u`, `Geist` `>= 20u`, `Geist Mono` `>= 16u` — zero `<text>` tags so GitHub never falls back to system fonts.
- **Unified `3u` dot pitch:** All 1-bit Bayer 4×4 dithered busts and marks render as pure horizontal RLE `<path shape-rendering="crispEdges">` scaled by `3`.
- **Single ember locus:** Idle busts carry zero ember; all `#FF7A1A` pixels sit inside one focal region per image.

## PNG exports

Raster exports are rendered from the SVGs with `rsvg-convert` (and `pickcheck-athena-bust.png` / `pickcheck-mark-dither-256.png` via nearest-neighbor scaling):

```sh
rsvg-convert -w 512 pickcheck-mark-128.svg -o pickcheck-mark-512.png
rsvg-convert -w 1280 pickcheck-lockup-horizontal.svg -o pickcheck-lockup-horizontal.png
rsvg-convert -w 1200 pickcheck-og-image.svg -o pickcheck-og-image.png
```
