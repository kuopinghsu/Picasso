# Theme files

Color themes for Picasso. Each file holds a `light` and a `dark` theme; loading or importing one
sets both. **Light theme** and **Dark theme** in the editor choose which of the two is shown.
Open **Settings → General → Edit theme colors…**: ten of them are ready-made, under
**Themes** (marked ★ below). The others are listed there under **More themes**, and **Import…**
reads a theme file from anywhere. Every Picasso download has these files in
its `themes` folder: beside `picasso.exe` in the Windows `.zip`, in the Linux `.tar.gz`, in
`/usr/share/picasso/themes` for the `.deb`, the AppImage and `make install` (under its
`PREFIX`), and in the `.dmg` and `Picasso.app/Contents/Resources/themes` on macOS. Copy a file
into the `themes` folder of Picasso's settings folder (the editor's **Themes folder** button opens it) to have it
listed under **Themes** too. To change a theme, edit it there and **Export…** it.

## Format

```json
{
  "name": "Darkroom",
  "light": { "background": "#F2F2F2", "accent": "#24599A" },
  "dark": { "background": "#1C1C1C", "stage": "#121212" }
}
```

Colors are `#RRGGBB`. [`docs/theme.schema.json`](../docs/theme.schema.json) is the JSON Schema of
the format; with `"$schema"` pointing to it, as exported files and the files here do, editors
such as VS Code complete the keys and check the colors. A color left out keeps Picasso's built-in color for that theme, so a theme
may name only what it changes; an unknown key is refused, as it is most likely a typing mistake.
A theme written with the previous names (`bg`, `toolbar`, `select`, and the rest) still opens.
The keys, in the order the editor lists them:

| Key | Colors |
|-----|--------|
| `background` | The library page and dialogs |
| `bar_background` | The header and the viewer toolbar |
| `tray` | The status bar at the bottom of the library |
| `sidebar` | The folder list, side panels, and the editor |
| `stage` | Behind the photo in the viewer |
| `well` | Inset areas such as the histogram and the curve graph |
| `item_selected` | Selected items |
| `item_hover` | Items under the pointer |
| `placeholder` | Photos not loaded yet |
| `text` | Text |
| `text_dim` | Secondary text |
| `border` | Dividers |
| `accent` | Text, outlines, and charts in the accent color |
| `button` | Primary buttons and the keyboard focus ring |
| `accent_text` | Text on primary buttons |
| `menu_background` | Menus and floating windows |
| `view_background` | Text fields |
| `view_background_alt` | Stripes of striped lists |
| `selection` | Selected text |
| `control` | Buttons at rest |
| `control_fill` | Checkboxes and slider rails |
| `border_strong` | Button outlines |
| `control_hover`, `control_hover_line` | A button under the pointer, and its outline |
| `control_pressed`, `control_active_line` | A button being pressed, and its outline |
| `danger` | Errors, warnings, and buttons that delete, with white text on them |
| `pin` | Map pins and everything about where photos were taken |
| `warning` | Places with photos on the travel map, and the marks that lead there |
| `success` | Statistics, from its sidebar icon to its charts |
| `star` | Stars |
| `folder_icon` | Folder icons |
| `album` | Albums |

Picasso also imports OxideMerge theme files, mapping their interface colors to these.

`button` also colors selection rings and the marks drawn over photos and map tiles, such as the
check mark of a selected photo, so it should stay dark enough for white marks over it.

## The themes

Each keeps text at 7:1 contrast or more on the page, the side panels, the header and selected
items, and secondary and accent text at 4.5:1, as a test checks.

| File | Name | Light | Dark |
|------|------|-------|------|
| `darkroom.json` | Darkroom | Neutral light grey | Neutral charcoal, for judging color |
| `paper.json` | Paper | Warm paper | Sepia night |
| `high-contrast.json` | High Contrast | Black on white | White on black |
| `colorblind-blue-orange.json` | Blue & Orange (red-green safe) | Grey with a blue accent | Charcoal with a sky-blue accent |
| `colorblind-teal-rose.json` | Teal & Rose (blue-yellow safe) | Warm grey with a rose accent | Charcoal with a pink accent |
| `github.json` | GitHub ★ | GitHub Light | GitHub Dark |
| `one.json` | One ★ | One Light | One Dark |
| `breeze.json` | Breeze ★ | Breeze Light | Breeze Dark |
| `breeze-classic.json` | Breeze Classic | Breeze Classic | Breeze Dark |
| `oxygen.json` | Oxygen ★ | Oxygen | Oxygen Dark |
| `oxygen-cold.json` | Oxygen Cold | Oxygen Cold | Oxygen Dark |
| `zion.json` | Zion | Zion | Zion Reversed |
| `nord.json` | Nord ★ | Snow Storm | Polar Night |
| `solarized.json` | Solarized ★ | Solarized Light | Solarized Dark |
| `solarized-bordered.json` | Solarized Bordered | Solarized Light Bordered | Solarized Dark Bordered |
| `catppuccin.json` | Catppuccin ★ | Latte | Mocha |
| `catppuccin-frappe.json` | Catppuccin Frappé | Latte | Frappé |
| `catppuccin-macchiato.json` | Catppuccin Macchiato | Latte | Macchiato |
| `gruvbox.json` | Gruvbox ★ | Gruvbox Light | Gruvbox Dark |
| `tokyo-night.json` | Tokyo Night ★ | Day | Night |
| `tokyo-night-storm.json` | Tokyo Night Storm | Day | Storm |
| `dracula.json` | Dracula ★ | Alucard | Dracula |
| `rose-pine.json` | Rosé Pine | Dawn | Rosé Pine |
| `eldritch-abyss.json` | Eldritch Abyss | Eldritch Dusk | Eldritch Abyss |
| `eldritch-cthulhu.json` | Eldritch Cthulhu | Eldritch Dusk | Eldritch Cthulhu |
| `yinkie.json` | YInkie | YInkie Light | YInkie Dark |
| `lavender.json` | Lavender | Lavender | Graphite, with a lavender accent |
| `ocean.json` | Ocean | Mint | Deep Ocean |
| `slate.json` | Slate | Soft Grey | Dim Slate |

## Color-blind friendly themes

Made for Picasso for people who tell some colors apart poorly. Besides the contrast above, they
don't rely on hue alone: the page, an item under the pointer, a selected item and selected text
differ in lightness too, as a test checks.

- **Blue & Orange** is for red-green color blindness (protanopia, deuteranopia). Its accent and
  buttons are the blue of the Okabe–Ito palette, selected items are blue, and selected text is
  orange, two hues these readers tell apart well.
- **Teal & Rose** is for blue-yellow color blindness (tritanopia). Its accent is rose, its
  buttons teal, and selected text teal on rose selections, avoiding blue against yellow.

Their marks take Okabe–Ito colors that differ in lightness as well as hue: vermillion map pins,
yellow (Blue & Orange) or orange (Teal & Rose) places with photos on the travel map, and the
bluish green of Statistics.

## Sources

Darkroom, Paper, High Contrast and the color-blind friendly themes were made for Picasso, under
Picasso's MIT License (see `LICENSE.md`).

The KDE themes take their colors from KDE Plasma color schemes, through the surfaces OxideMerge
maps them onto (the page, the header, the frame, menus, the view, and the hover and pressed
states). The theme keys use those names. Colors are adjusted where text on them was hard to
read. When a `kdeglobals` file is present, **Use the KDE Plasma color scheme** in Settings
follows the scheme in use; without that file the setting is hidden. Breeze and Oxygen remain
ready-made themes everywhere. Color schemes installed for Plasma are copied into the themes
folder of Picasso's settings folder and listed with the other theme files. A light and a dark
variant of one scheme are one theme file, and a scheme that is already ready-made, such as
Breeze, is not copied again. Breeze and
Breeze Classic come from [KDE Breeze](https://invent.kde.org/plasma/breeze) (`BreezeLight`,
`BreezeClassic` and `BreezeDark`), by Andrew Lake, Marco Martin, Nate Graham, Noah Davis, Neal
Gompa, David Redondo and Thomas Duckworth, under LGPL-2.0-or-later. Oxygen, Oxygen Cold and Zion
come from [KDE Oxygen](https://invent.kde.org/plasma/oxygen) (`color-schemes`), by the KDE
Community, distributed under the GPL (GPL-2.0-or-later).

GitHub, One, Catppuccin Frappé and Macchiato, Eldritch Abyss and Cthulhu, YInkie, Solarized
Bordered, Tokyo Night Storm, Lavender, Ocean and Slate are OxideMerge's themes of those names,
converted with the mapping Picasso uses to import OxideMerge theme files and adjusted where text
on them was hard to read. Lavender, Ocean and Slate were made for OxideMerge, under its MIT
License. GitHub takes its colors from
[primer/github-vscode-theme](https://github.com/primer/github-vscode-theme) by Primer, and One
from Atom's `one-light-syntax` and `one-dark-syntax` by GitHub Inc., both under the MIT License.
The Catppuccin variants, the Eldritch themes, YInkie, Solarized Bordered and Tokyo Night Storm
come from [sourcegit-org/sourcegit-theme](https://github.com/sourcegit-org/sourcegit-theme) by
sourcegit-scm, under the MIT License.

The others take their colors from the palettes of these projects, all under the MIT License,
adjusted where text on them was hard to read: [Nord](https://www.nordtheme.com) by Arctic Ice Studio and Sven Greb,
[Solarized](https://ethanschoonover.com/solarized/) by Ethan Schoonover,
[Catppuccin](https://catppuccin.com), [Gruvbox](https://github.com/morhetz/gruvbox) by Pavel
Pertsev, [Tokyo Night](https://github.com/enkia/tokyo-night-vscode-theme) by enkia,
[Dracula](https://draculatheme.com) by Zeno Rocha, and [Rosé Pine](https://rosepinetheme.com).
