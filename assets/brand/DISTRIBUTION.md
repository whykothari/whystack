# Distribution integration

These assets are ready to copy into the application's packaging tree. The kit supplies artwork and configuration examples for desktop and web distribution.

## macOS

For an app bundle, copy `icons/macos/whystack.icns` into `YourApp.app/Contents/Resources/` and set `CFBundleIconFile` in its Info.plist to `whystack.icns`.

For an Xcode project, copy `icons/macos/Assets.xcassets/AppIcon.appiconset` into the project's asset catalog and select AppIcon as the app icon set. The catalog includes 16, 32, 128, 256 and 512 point representations at 1× and 2×.

`whystack-dark.icns` is an alternate resource. App and OS integration determine when an alternate icon is used.

For an NSStatusItem, use `tray/macos/whystackTemplate.png` with `whystackTemplate@2x.png` as its retina representation and mark the NSImage as a template image. The 16-point pair is also available.

## Windows

Use `icons/windows/whystack.ico` as the executable or shortcut icon. It includes 16, 20, 24, 32, 40, 48, 64, 96, 128 and 256 px images. The unplated version has a transparent background. `whystack-tile.ico` provides the paper-backed alternative.

Use `icons/windows/png/` for packaging systems that request a specific target-size PNG. The `tray/` folder contains single-color ICO files for black or white tray artwork, selected by the application to suit the tray background.

## Linux

Copy the contents of `icons/linux/hicolor/` into the package's `share/icons/hicolor/` tree. For a per-user install, the target is usually `~/.local/share/icons/hicolor/`. The filenames use the icon name `whystack`.

The example desktop entry uses `Icon=whystack` and `Exec=whystack ui`. Include it in `share/applications/` and adjust the executable if the release uses a different launcher command.

The PNG exports cover 16, 22, 24, 32, 48, 64, 96, 128, 256, 512 and 1024 px. The scalable application SVG and the symbolic SVG are included in the corresponding hicolor folders. Refresh the installed theme cache as part of the package's normal installation hooks when the target distribution requires it.

## Web app and PWA

Copy `web/` contents into a public directory and add the contents of `web/head.html` to the page head. Keep the manifest beside its icon files so its relative paths resolve.

`favicon.ico` contains 16, 32 and 48 px representations. `favicon.svg` uses the flat mark and switches its base to Graphite on dark in dark mode. `apple-touch-icon.png` is 180 × 180 px. PWA icons are available at 192 and 512 px, with separate maskable versions that provide additional crop-safe padding. The pinned-tab SVG contains single-color artwork.

For a site hosted under a subpath, adjust link prefixes and the manifest's `start_url` and `scope` to match the deployment. `web/head.html` uses relative asset paths as a starting point.

## Repository and social previews

Use `repository/readme-header-light.png` on a light README background and its dark variant for dark mode. `repository/README-snippet.md` shows a theme-aware picture element. The PNG headers preserve the dimensional mark. SVG headers use the scalable vector companion.

Use one of the 1280 × 640 GitHub social images in the repository's Social preview setting. Both variants are below 1 MB. The 1200 × 630 Open Graph images are available for website share cards. Host the chosen Open Graph image at a public absolute URL and reference it in the page metadata.

The 512 px avatars include room for a circular crop. Use them for the project's profile or organization icon where appropriate.

## Asset verification

All exported PNGs, ICO frames, ICNS representations, SVG references and asset-catalog paths are checked before packaging. `manifest.json` records file dimensions, byte sizes and hashes. `SHA256SUMS` covers the files in the kit. Native icon loading and visual placement inside a packaged application remain part of the application's release testing.

## Platform references

- [Apple asset catalogs](https://developer.apple.com/documentation/xcode/configuring-your-app-icon)
- [Windows app icon construction](https://learn.microsoft.com/en-us/windows/apps/design/iconography/app-icon-construction)
- [Freedesktop icon theme specification](https://specifications.freedesktop.org/icon-theme/latest/)
- [GNOME application and symbolic icons](https://developer.gnome.org/documentation/tutorials/themed-icons.html)
- [GitHub repository social previews](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/customizing-your-repository/customizing-your-repositorys-social-media-preview)
