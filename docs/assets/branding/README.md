# PickCheck brand assets

Brand v3 (**Marble and Ember**) dark-only artwork for PickCheck, part of Pickforge Studio. This repository keeps its README and social assets under `docs/assets/branding/`.

| File | Use |
| --- | --- |
| `pickcheck-mark-128.svg` | Canonical solid twin-pan balance scales marble mark (`#E9E6DF` marble + `#FF7A1A` ember on 48-unit grid, scaled to `128 × 128`, for sizes `< 64 px`). |
| `pickcheck-mark-dither.svg`, `pickcheck-mark-dither-256.png` | 1-bit Bayer 4×4 dithered twin-pan balance mark with lower-right ember forge spill (for display sizes `>= 64 px`). |
| `pickcheck-mark-mono.svg` | Monochrome mark for single-color print. |
| `pickcheck-mark-512.png`, `pickcheck-mark-raster.png` | 512 px raster mark for surfaces that cannot use SVG. |
| `pickcheck-favicon.svg`, `pickcheck-favicon-{16,32}.png`, `pickcheck-favicon.ico` | Favicon source and fallbacks on `#0A0A0B`. |
| `pickcheck-app-icon.svg`, `pickcheck-app-icon-{32,64,128,256,512,1024}.png` | App icon tile on `#0A0A0B` for avatars and package listings. |
| `pickcheck-athena-bust.svg`, `pickcheck-athena-bust.png` | Athena 1-bit Bayer 4×4 dithered marble bust with lower-right ember rim light (original generated art; no photographs). |
| `pickcheck-wordmark.svg`, `pickcheck-wordmark.png` | Wordmark export (`PICKFORGE` in Geist Mono + `PickCheck` outlined in GFS Didot). |
| `pickcheck-lockup-horizontal.svg`, `pickcheck-lockup-horizontal.png` | README hero horizontal lockup (`960 × 260` SVG, `1440 × 390` PNG) with 1-bit dithered scales, outlined GFS Didot, and emerging Athena bust. |
| `pickcheck-lockup-stacked.svg`, `pickcheck-lockup-stacked.png` | Stacked product lockup with 1-bit dithered scales and outlined GFS Didot. |
| `pickcheck-stop-hook-mock.svg` | README product illustration (`1200 × 680`, width 900 in README): Athena in `needs you` forge state beside a floating `pickcheck explain` cognitive trace. |
| `pickcheck-og-image.svg`, `pickcheck-og-image.png` | Social card (`1200 × 630`) pairing outlined GFS Didot with the `132 × 158` 1-bit Athena bust. |
| `pickforge-studio-footer.svg` | Shared Pickforge Studio footer with the 72 px 1-bit dithered Lasca mark and outlined GFS Didot. |

## Visual language (Marble and Ember)

- **Palette (dark-only):** ground `#0A0A0B`, surface 1 `#0F0F11`, surface 2 `#17171A`, ink `#F2F2F3`, muted `#8B8B93`, hairline `rgba(255, 255, 255, 0.10)`, marble `#E9E6DF`, on-marble `#0A0A0B`, ember `#FF7A1A`.
- **Mark:** A monolithic marble twin-pan balance on a `48 × 48` grid with a circular lower-right chip cutout (`cx="36" cy="36.5" r="10.2"`) and a solid ember dot (`cx="36.5" cy="37" r="6.3"`). Never move the chip, recolor the marble or ember, or add glow filters.
- **Typography:** `GFS Didot` 400 (fallback `Bodoni Moda`, `Georgia`, `serif`) for display titles, `Geist` 400/500/600 for prose, and `Geist Mono` 400/500 for state labels and commands.
- **Bust:** Original 1-bit Bayer 4×4 dithered Athena bust rendered on `#0A0A0B` with lower-right `#FF7A1A` forge light.

## PNG exports

Raster exports are rendered from the SVGs with `rsvg-convert` (and `pickcheck-athena-bust.png` via nearest-neighbor 2× scaling to keep 1-bit pixels sharp):

```sh
rsvg-convert -w 512 pickcheck-mark-128.svg -o pickcheck-mark-512.png
rsvg-convert -w 1440 pickcheck-lockup-horizontal.svg -o pickcheck-lockup-horizontal.png
rsvg-convert -w 1200 pickcheck-og-image.svg -o pickcheck-og-image.png
```
