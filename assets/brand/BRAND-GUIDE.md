# whystack brand guide

## Identity

The Connected mark represents three coordinated modules working as one. Preserve its compact rounded triangular silhouette and orientation: Sky above, Graphite at lower left, Mineral on the right. Keep all three regions together.

Use the dimensional PNG or WebP for app icons and hero artwork. Use the paper-cut SVG for product UI, documentation, flat lockups and small digital graphics. Its curved negative-space seams are transparent and adapt to the background. Each module is a clean closed vector path; no clipping masks are used in the paper-cut or monochrome artwork. Use single-color artwork for trays, menu bars, pinned tabs and print. The gradient SVG uses the approved 03 contours. Three editable radial gradients give the modules soft upper-left lighting. The shadow SVG embeds raster artwork.

## Palette

| Name | HEX | RGB | Role |
| --- | --- | --- | --- |
| Sky | `#91B4CB` | 145, 180, 203 | Upper cap |
| Mineral | `#81AD9D` | 129, 173, 157 | Right module |
| Graphite | `#303F4C` | 48, 63, 76 | Lower-left base and primary lettering |
| Graphite on dark | `#5B7083` | 91, 112, 131 | Lower-left base on dark surfaces |
| Paper | `#FAF9F6` | 250, 249, 246 | Light surfaces and inverse lettering |
| Dark | `#19232D` | 25, 35, 45 | Dark surfaces |

Use Graphite on dark only for the Graphite part of the flat mark on dark surfaces.

The dimensional material uses highlights and shadows around these reference colors. Use Graphite or Paper for text; reserve Sky and Mineral for large accents and identity artwork. Do not assign small text to pastel colors without testing contrast on its actual background. CSS, JSON and GPL swatches are in `colors/`.

## Typography

The supplied lowercase wordmark uses Inter SemiBold with tightened spacing, converted to editable outlines. Use the provided artwork rather than retyping it. Inter Regular and Medium suit interface and body text; SemiBold suits headings. A system monospace stack suits code. Inter is distributed under the included SIL Open Font License; no font installation is required to use the outlined wordmarks.

## Space and scale

Keep a clear space of at least 15% of the visible mark width on all sides. Use the supplied horizontal and stacked lockup proportions. Do not stretch, rotate individual modules, add outlines or change their region mapping. Preserve transparent cuts in the paper-cut variant.

Use the mark at 24 px or larger when space permits. Dedicated 16 px favicon and tray exports are supplied for constrained UI. Use monochrome template artwork in system-controlled menu bars. Use a horizontal wordmark lockup at 160 px wide or larger and a stacked lockup at 120 px or larger.

## Surfaces and distribution

Use dark-lettered lockups on light surfaces, light-lettered lockups on dark surfaces. App icons and social previews name their background theme instead. Paper-cut seams reveal the surface behind the artwork. Avatars include circular-crop padding; PWA maskable icons have additional safe-area padding.

Use `DISTRIBUTION.md` for file mappings and integration examples. These examples must be wired into the application's packaging process; the kit does not modify application code or repository settings. The 3D source is a transparent raster master, not a mesh or Blender scene.
