# whystack branding kit

**Sky & Mineral / Paper cut**

The icon and logo kit for the selected **02 Connected** design, covering desktop releases, the web app, documentation and repository branding.

## Choose an asset

| Use | File or folder | Details |
| --- | --- | --- |
| Primary dimensional logo | `logo/whystack-mark.png` | Transparent 1024 × 1024 PNG |
| Logo with contact shadow | `logo/whystack-mark-shadow.png` | Transparent PNG with a subtle shadow |
| Scalable dimensional companion | `logo/whystack-mark.svg` | Editable Bézier paths with broad gradient shading |
| Flat color logo | `logo/whystack-mark-flat.svg` | Paper-cut vector with transparent curved separations; PNG and WebP companions |
| Flat color logo on dark surfaces | `logo/whystack-mark-flat-on-dark.svg` | Paper-cut vector with a Graphite on dark base |
| Flat logo size exports | `icons/flat/` | 16, 24, 32, 48, 64, 128, 256 and 512 px |
| Single-color logo | `logo/whystack-mark-mono-*.svg` | Dark, light and currentColor variants |
| Wordmark | `wordmark/` | Inter SemiBold, outlined SVG and transparent PNG |
| Logo and wordmark together | `lockups/` | Horizontal and stacked, dark and light lettering, plus flat and monochrome SVG/PNG variants |
| macOS app bundle | `icons/macos/whystack.icns` | Rounded paper tile with transparent outer padding |
| macOS dark variant | `icons/macos/whystack-dark.icns` | Rounded dark tile |
| Xcode asset catalog | `icons/macos/Assets.xcassets` | AppIcon catalog with 1× and 2× images |
| macOS icon source exports | `icons/macos/Whystack.iconset` | Standard PNG iconset through 1024 px |
| Windows app/executable | `icons/windows/whystack.ico` | Transparent symbol, ten size representations |
| Windows tile variant | `icons/windows/whystack-tile.ico` | Same size set on paper |
| Windows target sizes | `icons/windows/png/` | 16, 20, 24, 32, 40, 48, 64, 96, 128 and 256 px |
| Linux packages | `icons/linux/hicolor/` | PNG size folders, scalable SVG and symbolic SVG |
| Linux desktop entry | `icons/linux/whystack.desktop` | Example launcher using `whystack ui` |
| Menu bar / system tray | `tray/` | Black and white PNG/SVG/ICO, plus macOS template images |
| Browser / PWA | `web/` | Favicons, touch icon, pinned-tab mask, manifest and maskable icons |
| README header | `repository/readme-header-*.png` | Transparent light/dark headers, with vector SVG companions |
| Repository avatar | `repository/avatar-512.png` | Circle-crop-safe square image, light/dark variants |
| GitHub social preview | `repository/github-social-*-1280x640.png` | Light/dark images, each under 1 MB |
| Open Graph preview | `repository/open-graph-*-1200x630.png` | Light/dark share cards |
| General square exports | `icons/png/` | Light/dark PNGs from 16 to 1024 px |
| Visual overview | `whystack-brand-preview.png` | Primary logo, lockups, vector variants and small-size checks |
| Flat artwork overview | `whystack-flat-preview.png` | Flat marks on light and dark surfaces, monochrome mark, lockup and small-size exports |

A `dark` logo or lockup filename identifies dark lettering for a light background. A `light` filename identifies paper lettering for a dark background. App icons and social images name their background color instead.

## Artwork and sources

The native dimensional master is `source/whystack-connected-master.png`, at 1301 × 1190 px. It is a high-resolution recreation of the selected concept. The primary PNG exports preserve its texture and lighting.

The colored and monochrome SVGs are editable vector interpretations of that master. Their Bézier geometry is in `source/mark-paths.json`. They preserve the connected form while simplifying the material into shapes and shading. The paper-cut companion follows the original silhouette with three independent, smoothly joined closed Bezier paths. Transparent curved separations are built into the contours, avoiding clipped seam intersections and chipped edges. Sky fills the upper cap, Mineral fills the right module, and Graphite fills the lower-left base. The dark-surface flat mark uses Graphite on dark for the base. Wordmark SVGs contain outlined letter paths with no font dependency. The shadow SVG embeds the dimensional PNG to preserve the same textured appearance as the primary logo.

The `lockups/` PNGs pair the dimensional raster mark with outlined lettering. Their SVG companions pair the editable vector mark with the same lettering.

`Whystack_Brand_Guide.pdf` is the visual identity reference. `BRAND-GUIDE.md` covers palette and typography. `colors/` includes JSON, CSS tokens, SVG swatches and a GIMP palette. `DISTRIBUTION.md` maps files to release targets and includes integration examples.

## Rebuild exports

Use Node.js 20.9 or later. From this directory, run the following commands.

```sh
npm install
npm run build
```

`tools/build.mjs` reads the three source JSON files and the native PNG master, then rebuilds the image exports, native icon containers, previews, manifest and checksums. It uses Sharp and runs on macOS, Windows or Linux. The exported icons can be used directly without installing build dependencies.

To rebuild the optional visual PDF guide, install ReportLab and Pillow, run `python3 tools/build-guide.py`, then run `npm run build` again to refresh the manifest and checksums. The exported PDF is included, so these dependencies are only needed to regenerate it.

Run a checksum verification after extracting the archive.

```sh
shasum -a 256 -c SHA256SUMS
```

On Linux, `sha256sum -c SHA256SUMS` provides the equivalent check.

## License

All rights are reserved. These files are public to view, but nobody may use them without written permission. See `LICENSE`. The Inter notice is included at `wordmark/Inter-LICENSE.txt`.
