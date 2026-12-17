# Picasso

English | [繁體中文](README_zh-TW.md)

![Picasso](images/banner.jpg)

Picasso is a free, open-source photo library, viewer and editor for **Windows, macOS and Linux**. Organize photos in your existing folders, browse them by date or location, and edit them without changing the original files.

Inspired by Picasa, Picasso is written in Rust. It stores your library and edits locally. No cloud account is required, and photos are uploaded only when you publish a Story to your own WordPress site.

[Download](https://github.com/kuopinghsu/picasso/releases/latest) · [User guide](docs/USER_GUIDE.adoc) · [Release history](CHANGELOG.md)

![Photo library](docs/images/en/picasso.png)

## Contents

- [Features](#features)
- [Installation](#installation)
- [Getting started](#getting-started)
- [Configuration and data](#configuration-and-data)
- [Privacy and limitations](#privacy-and-limitations)
- [Documentation](#documentation)
- [Development](#development)
- [Releases](#releases)
- [Contributing](#contributing)
- [License](#license)

## Features

### Organize and find photos

- Browse a date-grouped thumbnail grid with folders, albums, captions and starred photos.

- Search by filename, folder path, caption, camera, lens or album. Combine a date with words, such as `2019-05 beach`.

- Use search filters such as `type:raw`, `gps:yes`, `is:edited`, `date:last-week` and `size:>20mb`, exclude terms with `-`, and reuse recent searches.

- Open a photo from your file manager to view it without adding its folder, go back and forward between views, pin folders to the top, and take a quick look at a photo with Space.

- Move or copy photos to another folder, choosing what happens to files with the same name, trim a video into a new copy, and drag photos to other apps on macOS and Windows.

- Rename photos and videos from a date or metadata pattern. Preview names before applying them and undo renames, including after restarting Picasso.

- Scan folders in the background and watch for changes, detecting folders that are renamed, moved or deleted. Import stars, captions and rotation from Picasa metadata files.

- Find identical files by comparing their contents and verifying their SHA-256 hashes. Review the results before moving unwanted copies to the system trash.

- View library statistics by date, camera, lens, focal length and location coverage.

| Search with filters | Quick look |
| --- | --- |
| ![Search with filters](docs/images/en/search.png) | ![Quick look](docs/images/en/quicklook.png) |

| Rename files from a pattern | Fix the date taken |
| --- | --- |
| ![Rename files from a pattern](docs/images/en/rename.png) | ![Fix the date taken](docs/images/en/adjustdate.png) |

### View, edit and export

- View photos with zoom, pan, a filmstrip, EXIF details, a histogram and a slideshow. Play videos with sound when FFmpeg is installed.

- Adjust light, tone curves, white balance, color, detail and effects. Use presets, crop, perspective correction, corner transforms and linear or radial masks.

- Filter edited photos independently of the sort order, and clear searches or filters directly from empty views.

- Auto adjust a photo in one click (Shift+A): tone, white balance, color and level together, as one step you can undo. Portraits stay soft and get less color; scenes get more contrast and color. The horizon is leveled and leaning verticals are made upright. Auto tone, Auto white balance, Auto color and Auto level are also available one at a time.

- Keep edit history with undo, redo and before-and-after comparisons. Copy settings to other photos; crop and transform settings are excluded.

- Export edited copies as JPEG, PNG or TIFF, individually or in batches. Choose the output size and JPEG quality.

Copy an edited photo to the clipboard, copy file paths, or open a file in its default application. Slideshows support shuffle and fade transitions.

| Viewer | Editor |
| --- | --- |
| ![Viewer](docs/images/en/viewer.png) | ![Editor](docs/images/en/editor.png) |

One-click Auto adjust on a photo taken looking up at a building: the leaning towers are made upright, and contrast and color are brought up.

![Auto adjust, before and after](docs/images/en/auto-adjust.gif)

| Crop | Export |
| --- | --- |
| ![Crop](docs/images/en/crop.png) | ![Export](docs/images/en/export.png) |

### Explore locations and GPS tracks

- Show photos with GPS coordinates in **Places**, using OpenFreeMap, OpenStreetMap, CARTO or Esri maps. Place photos manually or match their capture times to a GPS track. Search and star filters also apply in Places; select a track to find photos taken along it.

- Display GPX and KML tracks and Polarsteps JSON location exports. Edit track points, remove outliers, simplify paths and export a new GPX or KML copy.

- Use **Travel Map** to see countries and supported regions where your photos were taken. Its globe and flat map use built-in Natural Earth boundaries and work offline.

![Places](docs/images/en/places.png)

| GPS track editor | Geotag from a GPS track |
| --- | --- |
| ![GPS track editor](docs/images/en/trackedit.png) | ![Geotag from a GPS track](docs/images/en/geotag.png) |

| Travel Map | Library statistics |
| --- | --- |
| ![Travel Map](docs/images/en/travelmap.png) | ![Library statistics](docs/images/en/statistics.png) |

### Trips, Stories and publishing

- Gather the photos of a journey from any folders into a **Trip**. **Suggest trips** finds journeys in the library by date. **Suggest days** sorts photos into Days by camera time in the Trip's time zone, and sends uncertain times to review instead of guessing. Trips never change your photos.

- Group a Trip's photos into Places, link GPS tracks, keep tickets, bookings and links as private resources, and find burst sequences with **Similar photos**.

- Write a **Story** from a Trip's photos with headings, text, photos, galleries, grids, route maps and practical information. Frame its cover, choose one of four templates, undo any change, and preview it in your web browser.

- Export a Story as a web page or Markdown folder that works offline, or move a whole Trip to another computer as a `.picassotrip` package.

- Publish a Story to your own self-hosted WordPress site. It is saved as a draft and made public only after you confirm what readers will see. Photos are sent at 2048 or 1280 pixels, without location metadata.

| Suggest trips | A Trip and its Days |
| --- | --- |
| ![Suggest trips](docs/images/en/suggesttrips.png) | ![A Trip and its Days](docs/images/en/trip.png) |

![Writing a Story](docs/images/en/story.png)

### Languages and appearance

The interface supports English, Traditional Chinese, Simplified Chinese, Japanese, Korean, German, Spanish, French, Italian and Brazilian Portuguese. In **Settings → General**, choose a language, a light, dark or system appearance, and a color theme: one of ten ready-made themes such as Breeze, Nord and Solarized, another theme file, your own colors with **Edit theme colors…**, or your KDE Plasma color scheme. See [Theme files](themes/README.md).

| Settings | Help & Shortcuts |
| --- | --- |
| ![Settings](docs/images/en/settings.png) | ![Help & Shortcuts](docs/images/en/help.png) |

## Installation

Download a package from [GitHub Releases](https://github.com/kuopinghsu/picasso/releases/latest). Choose x64 for Intel or AMD systems, or Arm64 for 64-bit Arm systems. Release downloads also include English and Traditional Chinese PDF user guides and a SHA-256 checksum file.

### Windows

Supports Windows 10 and 11 on x64 and Arm64. Download the matching `.exe` and run it, or extract the `.zip` package. No installer is required.

### macOS

Supports macOS 11 or later on Apple silicon and Intel Macs. Open the `.dmg` and drag **Picasso** to **Applications**. The `.zip` provides the application bundle as an alternative.

Check the release notes for signing and notarization status. If an unnotarized build is blocked, try opening it once, then choose **Open Anyway** in **System Settings → Privacy & Security**.

### Linux

- **AppImage:** available for x64 and Arm64; targets Ubuntu 20.04, RHEL 8, Debian 10 and newer. Run `chmod +x <filename>.AppImage`, then open the file. If FUSE is unavailable, start it with `--appimage-extract-and-run`. [AppImageUpdate](https://github.com/AppImageCommunity/AppImageUpdate) can update it to the latest release.

- **Debian package:** for Ubuntu 22.04 and newer. Install with `sudo apt install ./<filename>.deb`.

- **TAR archive:** built on Ubuntu 22.04. It includes the executable, desktop entry and icon for manual installation.

File dialogs use the XDG desktop portal, normally provided by the desktop environment. AppImages include application libraries, but require the system’s glibc and graphics driver.

### Optional video support

Video playback and thumbnails require both FFmpeg and ffprobe. Photos work without them. Install FFmpeg using the command for your system:

- Windows: `winget install Gyan.FFmpeg`

- macOS: `brew install ffmpeg`

- Debian or Ubuntu: `sudo apt install ffmpeg`

Picasso searches `PATH`, the application folder, common WinGet and Homebrew locations, and `PICASSO_FFMPEG` (a folder or the FFmpeg executable). For a portable setup, place both executables beside the app or in an `ffmpeg` subfolder.

## Getting started

1. Launch Picasso. On first launch, it adds your Pictures folder if available. Photos appear as the background scan progresses.
2. Use **+ Import**, or drag a folder onto the window, to add more folders. Picasso indexes files in place; it does not move them into a managed folder.
3. Select a photo and press **Enter** to view it, **E** to edit it or **S** to star it. Use albums and captions to organize your library.
4. Choose **Export…** to save an edited copy. Edits stay in the library until exported; the original file is unchanged.
5. Press **F1** or **?** for Help & Shortcuts. Press **F5** to rescan folders.

### Command-line usage

Pass photo folders, or a photo to open, to the executable, or use the geotag command to match photos to a track. These examples assume `picasso` is in your `PATH`; otherwise use its full path.

```sh
picasso ~/Pictures ~/Photos
picasso --version
picasso geotag day1.gpx day2.gpx ~/Pictures/Trip --offset +01:00 --dry-run
picasso geotag --from-photos ~/Pictures/Trip --dry-run
picasso geotag --help
```

The first geotag example uses two tracks; the second uses photos with GPS coordinates. Both preview matches without saving changes. Remove `--dry-run` to save locations in the library and `.picasso-geotags.json` files beside the photos. Set the offset to the camera clock’s UTC offset; the preview suggests another offset if it would match more photos.

## Configuration and data

Open **Settings** with the gear button. Configure language, theme, watched and excluded folders, file types, map sources, GPS track defaults and storage. **Settings → Storage** shows the actual data paths and provides cache and backup controls.

### Storage locations

The library is stored in `picasso.db`. Preferences are stored separately in `settings.json`. Default folders are:

- **Windows:** library `%APPDATA%\Picasso\picasso\data`; cache `%LOCALAPPDATA%\Picasso\picasso\cache`; settings `%APPDATA%\Picasso\picasso\config\settings.json`.

- **macOS:** library `~/Library/Application Support/app.Picasso.picasso`; cache `~/Library/Caches/app.Picasso.picasso`; settings `~/Library/Application Support/app.Picasso.picasso/settings.json`.

- **Linux:** library `~/.local/share/picasso`; cache `~/.cache/picasso`; settings `~/.config/picasso/settings.json`.

The cache contains thumbnails, map tiles and duplicate-search hashes. It can be cleared from Settings and rebuilt. A CARTO API key in the settings file is encrypted for the current computer; enter it again after moving the settings to another computer.

### Backups and recovery

At startup, Picasso creates a library backup if the latest backup is at least one week old, or if none exists. It keeps the five newest backups in a folder beside the database. Use **Settings → Storage** to create or restore a backup manually.

**Library backups do not include your photo and video files or the settings file.** Back up those files separately. Library backups include albums, stars, captions, edits and their history, presets, GPS tracks, Trips and Stories, and records of what was published. WordPress passwords are kept in the system's credential store, not in backups.

If the database cannot be opened, Picasso shows recovery options. A damaged library can be preserved and replaced with a readable backup or a new library. A busy or inaccessible library is not replaced. See the [user guide](docs/USER_GUIDE.adoc) for recovery steps.

Renaming history is stored in `.picasso-renames.json` beside your photos. Keep it with your media to retain the ability to undo earlier renames.

## Privacy and limitations

- **Network access:** photo browsing and editing work locally. Online maps download tiles; elevation lookup downloads terrain tiles for the track area. These requests reveal the requested map or terrain areas to the provider. Looking up place names, when turned on in Settings, sends positions rounded to about 100 m to OpenStreetMap. Travel Map uses built-in boundaries and works offline.

- **Publishing:** only when you choose, a Story's text and photos rendered from your edits are sent to the WordPress site you connect. Uploaded photos can be accessed by their URL even while the post is a draft. Camera metadata is included only if you choose to keep it. Location metadata is always removed. You can separately choose to show selected Places on the post's map. Only self-hosted WordPress sites with an Application Password are supported. Passwords are kept in macOS Keychain, Windows Credential Manager or a Secret Service keyring on Linux; without one, a password lasts until Picasso quits.

- **Updates:** automatic update checks are enabled by default and contact GitHub at most once a day. Disable them in **Settings → General**. Picasso does not install updates itself: download them from the release page, or update an AppImage with AppImageUpdate.

- **Original files:** photo edits, rotations and date corrections are stored in the library. GPS matching also writes sidecar files. Explicit file operations, such as renaming files or moving photos to the trash, affect the files on disk.

- **Formats:** supports JPEG, PNG, GIF, WebP, BMP, TIFF, HEIC/HEIF and camera RAW. Some unsupported RAW models use the camera’s embedded JPEG preview. Video requires FFmpeg and cannot be edited.

- **Editing scope:** no AI masks, healing, multi-image HDR merging, panorama stitching or lens profiles. HDR controls adjust a single photo.

- **Track import:** the library scanner supports GPX, KML and Polarsteps JSON. It does not index KMZ archives or area outlines.

## Documentation

- [User guide — English](docs/USER_GUIDE.adoc) and [Traditional Chinese](docs/USER_GUIDE_zh-TW.adoc): detailed workflows, shortcuts and troubleshooting.

- [Database](docs/DATABASE.md): library contents, schema versions and migrations.

- [Trips and Stories](docs/TRAVEL.md): how travel photos are organized into Trips and Stories, and the decisions behind it.

- [Testing](docs/TESTING.md): automated coverage and manual release checks.

- [Performance](docs/PERFORMANCE.md): benchmarks and external or network drive behavior.

- [Theme files](themes/README.md): the theme file format, the themes that come with Picasso and their sources.

- [Release procedure](docs/RELEASING.md) and [changelog](CHANGELOG.md).

## Development

### Build from source

Install Rust **1.95 or newer** and a C compiler; SQLite is built from source. On Windows, use Visual Studio Build Tools with **Desktop development with C++** and the Windows SDK. On macOS, install the command-line tools with `xcode-select --install`.

On Debian or Ubuntu, install the build dependencies:

```sh
sudo apt install build-essential pkg-config libasound2-dev libxkbcommon-dev libgl1-mesa-dev
```

On Fedora, install the corresponding packages:

```sh
sudo dnf install gcc pkgconf-pkg-config alsa-lib-devel libxkbcommon-devel mesa-libGL-devel
```

Run these commands from the repository root:

```sh
cargo build --release --locked
cargo run --release --locked -- ~/Pictures
cargo test --release --locked
```

The executable is `target/release/picasso` on macOS and Linux, or `target/release/picasso.exe` on Windows. Release builds provide better scanning, thumbnail and editing performance than debug builds.

### macOS development signing

macOS Keychain treats each ad hoc signed build as a new application. It can ask twice for each saved WordPress password, and the **Always Allow** choice does not carry over to the next build.

Run `make sign-identity` once to create a self-signed code-signing certificate named `Picasso Development` in your login keychain. Then `make` and `make run` use that certificate to sign `target/release/picasso`. Use `SIGN_IDENTITY=...` to choose another identity. Approve the initial keychain prompts with **Always Allow** so later builds can reuse that permission. Direct `cargo` builds do not use this signing step.

CI release builds use ad hoc signing unless Developer ID credentials are configured.

### Linux AppImage packaging

To build the Linux AppImage on any system with only Docker installed, run `make appimage-docker`. It builds in an AlmaLinux 8 container (glibc 2.28), as CI does, so the AppImage in `dist/` runs on RHEL 8.4 and newer. `APPIMAGE_PLATFORM=linux/arm64` builds the Arm64 one instead. `make appimage-docker-check` then checks it in a bare AlmaLinux 8.4 container: every library and glibc symbol it needs must be there. An AppImage from `make appimage` runs only on systems as new as the one that built it. Neither embeds update information unless built with `UPDATE_INFORMATION=github`, which also writes the `.zsync` file AppImageUpdate reads beside the AppImage. CI does this for release tags only: AppImageUpdate compares files, not versions, so it would replace a newer build with the older latest release.

### Renderer

OpenGL is the default renderer. Set `PICASSO_RENDERER=wgpu` to select the alternative wgpu renderer.

### Project structure

- Application views and workflows: [src/app/](src/app).

- Image processing and edit settings: [src/edit/](src/edit).

- Library storage, scanning and thumbnails: [src/db.rs](src/db.rs), [src/worker.rs](src/worker.rs) and [src/thumbs.rs](src/thumbs.rs).

- GPS tracks and geotagging: [src/track.rs](src/track.rs), [src/track_edit.rs](src/track_edit.rs) and [src/geotag.rs](src/geotag.rs).

- Translations: [src/i18n/](src/i18n) and language selection in [src/i18n.rs](src/i18n.rs).

### Checks and maintenance

The [Makefile](Makefile) provides build, test, benchmark, documentation and packaging commands. Run `make help` for all targets. Common commands are:

- `make check`: type-check the application and tests.

- `make fmt`: format the Rust code; `make fmt-check`: check formatting without changing files.

- `make lint`: run Clippy; warnings are reported but are not treated as errors.

- `make test`: run release-mode tests; use `make test T=backup` to select tests by name.

- `make docker-test`: run those tests in Ubuntu 22.04 with only Docker installed, as CI's Linux checks do. `make docker-test T=backup` runs the matching tests.

- `make check-ci`: test CI job selection, git comparisons and the final status check.

- `make check-docs`: verify documentation links, bilingual structure, commands and settings against the source.

- `make ci`: check Rust formatting, type-check, run Clippy, run tests, and check dependency advisories and licenses. Requires cargo-deny.

- `make guide` and `make guide-pdf`: build both user guides as HTML or PDF. Require Asciidoctor or Asciidoctor PDF and the fonts described in the Makefile.

- `make update-snapshots`: take the README and user guide pictures in `docs/images` again, in English and Traditional Chinese, from the sample photos in `samples/Spain`. `ARGS="editor places"` retakes only those.

CI runs daily at 17:00 Taiwan time (09:00 UTC), selecting checks from changes since the last successful daily run. Ordinary commits and pull requests do not trigger CI. Rust changes run formatting and tests on Linux x64. Documentation, WordPress and guide PDFs have separate checks; dependencies are audited every day. Daily runs never build packages: only version tags and manual runs do, and they perform the full Windows and Linux x64/Arm64 tests, macOS universal build, benchmarks, package startup checks and guide builds. The final **CI checks** result reports whether all selected jobs passed. See the [workflow](.github/workflows/ci.yml) for the complete checks.

## Releases

A version tag such as `v0.9.5` triggers publication. It must match the version in Cargo.toml and a dated section in CHANGELOG.md. Tags containing a hyphen are published as pre-releases. CI reads the changelog to generate release notes; it does not edit it.

Each release includes Windows executables and ZIP packages, Linux TAR, Debian and AppImage packages for both architectures, and macOS universal DMG and ZIP packages. It also includes two PDF guides, RAW decoder source and SHA-256 checksums. Packaged distributions include third-party license notices; the standalone Windows executable does not.

Follow [the release checklist](docs/RELEASING.md) before tagging. Published releases are immutable: correct a failed or incorrect release with a new patch version instead of moving a tag or replacing published files.

## Contributing

Bug reports, feature requests, documentation improvements and translations are welcome through [GitHub Issues](https://github.com/kuopinghsu/picasso/issues) and pull requests. Describe how to reproduce a problem and include the version shown in **About**. For code changes, run the relevant tests and documentation checks before submitting.

## License

Picasso is licensed under the [MIT License](LICENSE). Third-party dependencies have their own licenses. Generate their notices with `make notices`; release packages include the resulting notices file.

The sample photos in `samples/` and the pictures of them in `docs/images` and the user guides are not covered by the MIT License: they are copyright © 2025 Kuoping Hsu, all rights reserved, and may be used only to demonstrate Picasso. See [samples/LICENSE.md](samples/LICENSE.md).
