# Pickforge Talanton brand assets

Brand v3 ("Marble and Ember") artwork for **Pickforge Talanton** (formerly PickCheck). Dark-first frameless monograph plates on `#0A0A0B`, warm marble `#E9E6DF`, and strictly one `#FF7A1A` ember locus per image. All typography in the plate SVGs is outlined as pure `<path>` geometry (GFS Didot, Geist, Geist Mono) so GitHub renders them identically on every machine without font fallbacks.

| File | Use |
|---|---|
| `talanton-lockup-horizontal.svg`, `talanton-lockup-horizontal.png` | README hero plate (`1280 × 640`, frameless `#0A0A0B`): monumental off-bleed Athena bust (`idle`, zero ember), Didot title, single sentence, and `56u` scales seal. |
| `talanton-stop-hook-mock.svg` | README stop-hook diptych (`1280 × 800`): Athena (`needs you`) facing an annotated `#E9E6DF` marble proof sheet with `talanton explain` marginalia and sum ledger (`20 > 15`). |
| `talanton-og-image.svg`, `talanton-og-image.png` | Open Graph / social preview plate (`1200 × 630`). |
| `pickforge-studio-footer.svg` | Studio colophon footer (`1280 × 280`): centered `111u` dithered Lasca, `Pickforge Studio`, and calm mono index. |
| `talanton-app-icon.svg`, `talanton-app-icon-{32,64,128,256,512,1024}.png` | Solid scales app icon on `#0A0A0B` for avatars and package listings. |
| `talanton-favicon.svg`, `talanton-favicon-{16,32}.png`, `talanton-favicon.ico` | Favicon vector source and raster fallbacks. |
| `talanton-mark-128.svg`, `talanton-mark-512.png`, `talanton-mark-raster.png` | Solid scales mark (`< 64px` and raster surfaces). |
| `talanton-mark-mono.svg` | Monochrome scales mark for print or single-color contexts. |
| `talanton-mark-dither.svg`, `talanton-mark-dither-256.png` | 1-bit Bayer 4×4 dithered scales mark (`37×37` logical grid at `3u` pitch). |
| `talanton-athena-bust.svg`, `talanton-athena-bust.png` | Standalone Athena bust in 1-bit Bayer 4×4 dither (`360 × 432`, `3u` pitch, idle). |
| `talanton-lockup-stacked.svg`, `talanton-lockup-stacked.png` | Stacked lockup (`480 × 380`) with dithered scales mark. |
| `talanton-wordmark.svg`, `talanton-wordmark.png` | Editorial Didot wordmark (`600 × 190`). |

## Palette & grammar

- **Canvas:** `#0A0A0B` (obsidian), frameless full-bleed plates with zero card borders or gradients.
- **Marble:** `#E9E6DF` (statues, dithered marks, and annotated manuscript sheet); `#F2F2F3` (primary ink); `#8B8B93` (secondary ink).
- **Ember:** `#FF7A1A` — reserved for strictly one locus per image (the scales dot in the hero/OG, Athena's rim + `needs you` in the diptych, the Lasca dot in the colophon).
- **Dither pitch:** unified `3u` square dot pitch (`shape-rendering="crispEdges"`), pure vector horizontal run-length paths.
