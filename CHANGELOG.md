# Changelog

All notable changes to Picasso are listed here, newest first. Each release on GitHub uses its
section of this file as the release notes.

## [0.9.7] - Unreleased

### Added

- One-click *Auto adjust* in the editor, the wand button beside the clipping button or Shift+A:
  it balances exposure and contrast, sets the white balance and the strength of the colors,
  levels a tilted horizon, and makes verticals that lean together upright, as one step. A
  portrait, told by the skin in the middle of the photo, stays brighter and softer; a scene gets
  more contrast and livelier color. The ··· menu has *Auto tone*,
  *Auto white balance*, *Auto color* and *Auto level* on their own.
- Opening a photo or video with Picasso from a file manager, or passing one on the command line,
  shows it in the viewer with the other photos of its folder. A folder outside the library is
  added only until Picasso quits, unless *Keep in library* keeps it. When Picasso is already
  running, the file opens in that window. Picasso is offered in *Open With* on macOS, and
  *Settings → File types* on Windows adds it to *Open with*.
- Search words `date:today`, `date:yesterday`, `date:this-week`, `date:last-week`,
  `date:this-month`, `date:last-month`, `date:this-year` and `date:last-year`, and `size:` with a
  file size, such as `size:>20mb`, `size:5-10mb` or `size:-500kb`.
- Back and forward arrows in the header, with Alt+← and Alt+→ and a mouse's back and forward
  buttons, return to the folders, albums, Trips and other views you came from.
- *Move to folder…* and *Copy to folder…* put the selected photos' files in another folder and
  ask whether to keep both, replace or skip files with the same name. A photo moved within the
  library keeps its stars, captions, albums, edits and place.
- *Trim video…* saves the part of a video between a start and an end as a new file beside it,
  without re-encoding. It needs FFmpeg.
- Thumbnails can be dragged to other apps on macOS and Windows.
- Space in the grid shows a quick look at the selected photo.
- Ctrl and the mouse wheel, or a pinch, over the grid change the thumbnail size.
- *Pin to top* on a folder lists it under *Pinned* above the folder tree.
- *Show* *All* / *Photos* / *Videos* above the library grid, next to *Edited
  only*. When a kind is turned off in *Settings → File types*, that chip is
  disabled with a hint, and the empty state can open File types.
- Starting with this version, AppImages can be updated with AppImageUpdate and similar tools,
  which download only the parts that changed. Each AppImage looks for a newer version in the
  latest GitHub release, where each AppImage now has a `.zsync` file beside it; pre-releases are
  never offered as updates, and pre-release AppImages do not update themselves. AppImages of
  0.9.6 and earlier cannot update this way, so download this version once by hand.
- Theme editor, from *Edit theme colors…* in Settings → General: change any of the 33 colors
  of the light and dark themes, from the page and its controls to map pins, stars and the
  green of Statistics, with a picker or a hex code and see them at once on every page
  and in a small sample of the library; filter the colors by name, put back one built-in color
  or all of them, and Cancel to undo the session. Ten ready-made themes, each with a light and a
  dark theme, load with a click: Breeze, Catppuccin, Dracula, GitHub, Gruvbox, Nord, One, Oxygen,
  Solarized and Tokyo Night. *Light theme* and *Dark theme* switch those two appearances. Nineteen
  more theme files come with the source to import: Darkroom (neutral greys for judging color),
  Paper, High Contrast, two color-blind friendly themes (Blue & Orange for red-green color
  blindness, Teal & Rose for blue-yellow), the KDE Plasma schemes Breeze Classic, Oxygen Cold and
  Zion, Rosé Pine, and
  the rest of OxideMerge's themes: Catppuccin Frappé and Macchiato, Eldritch Abyss and Cthulhu,
  Lavender, Ocean, Slate, Solarized Bordered, Tokyo Night Storm and YInkie. Themes
  export to and import from JSON theme files, OxideMerge theme files included; theme files put
  in the `themes` folder of the settings folder are listed with the ready-made ones. The source
  has all the theme files in its `themes` folder, and so does every download (in
  `/usr/share/picasso/themes` for the `.deb` and the AppImage, and in
  `Picasso.app/Contents/Resources/themes` on macOS), and `docs/theme.schema.json` describes the
  format for editors that complete and check JSON.
- Fonts in Settings → General: the font family and size of the interface and of the Story
  editor's text, each with a line of sample text. By default the interface follows the desktop's
  font and size (San Francisco at 13 pt on macOS; the message font on Windows, at 10.5 pt by
  default, as modern Windows apps use; and the KDE, GNOME or fontconfig font on Linux, at 10 pt
  when the desktop names no size), and the Story editor uses the interface's font a little larger.
  Any installed family can be picked instead; a size from 6 to 24 points for the interface, or 8
  to 40 for the Story editor, can be typed, to a tenth of a point, or picked on a slider at 0.8×,
  1×, 1.1×, 1.3× or 1.5× of the default size; Reset puts back the defaults. Text throughout the interface,
  and the height of controls, follow the interface size.
- `make docker-test` runs the tests in Ubuntu 22.04 with only Docker installed,
  the system CI's Linux checks use, so Linux-only code can be tested on macOS
  and Windows. `make docker-test T=backup` runs the matching tests.

### Fixed

- An open drop-down or submenu keeps the theme’s text color and outline. It had kept egui’s own gray ones.
- A library folder deleted from the root of a connected drive, such as `C:\Photos` or `/photos`, leaves the library. It had been kept as if that drive were unplugged.
- Dragging a photo or video to another app on macOS no longer prints `sandbox_extension_consume failed` on the terminal.

### Changed

- *Auto* white balance goes by the photo's near-gray areas, so a blue sky or warm stone no
  longer swings it, and *Auto tone* no longer brightens photos as much or flattens their contrast.
- The editor's clipping button shows a histogram with marked corners instead of a warning sign.
- *Create trip…* in *Suggest trips* sets the trip's time zone from where most of its photos were
  taken, by their GPS positions or places. The time zone borders are timezone-boundary-builder
  data, packaged with Picasso.
- In the viewer, the next and previous photos keep the zoom, such as actual size after a
  double-click, instead of going back to fitting the window.
- The library's toolbar has the theme button the viewer's has, and the viewer's has Settings:
  both end with the theme button, Help and Settings, in that order.
- Both user guides are reorganized by task: getting started, the library window, finding,
  viewing, organizing, managing files, editing, exporting, maps, GPS tracks, Trips and Stories,
  settings, and storage. They show pictures of every main tool, in English and Traditional
  Chinese, including adjusting dates, geotagging from a track and writing a Story.
  `make update-snapshots` takes them from `samples/Spain`, eight photos of a trip and its GPX
  track, so they come out the same on every computer.
- `serde_json` is 1.0.157, for RUSTSEC-2026-0649 and RUSTSEC-2026-0650.
- Updated Serde, Serde Core and Serde Derive to 1.0.230 after 1.0.229 was yanked.
- *Use the KDE Plasma color scheme*, in Settings → General when a KDE Plasma
  `kdeglobals` file is present, follows that scheme and keeps following it when it changes.
  Without that file the setting is hidden. Breeze and Oxygen stay among the ready-made themes.
  Color schemes installed for Plasma are copied into the themes folder. A light and a dark
  variant of one scheme are copied as one theme file. A scheme that is already a ready-made
  theme, such as Breeze, is not copied again.
- Theme colors use KDE Plasma's names, the same ones OxideMerge uses: the page is `background`,
  the header `bar_background`, a selected item `item_selected`, secondary text `text_dim`, and
  so on. A theme saved with the previous names still opens. Breeze, Breeze Classic, Oxygen,
  Oxygen Cold and Zion are rebuilt from that mapping.
- *Settings → File types* now only filters what the library shows. Ticking or
  unticking a type updates the library at once—no Apply and no rescan—and does
  not remove files from the library; scans still index every type, and unticked
  types are hidden until you tick them again. Stars, captions and edits stay.
- The library title and status bar show *N of M photos* while a visibility
  filter (file types, *Edited only*, *Photos* / *Videos*, and so on) hides some
  of the loaded items. The font *Scale* slider keeps a smaller thumb with a
  larger hit target.

## [0.9.6] - 2026-11-28

### Added

- Table blocks in Stories: pick the number of columns and rows on a grid of squares in the
  + menu, or type /table 4x5; add or remove a row or column at a cell from its right-click
  menu or Rows and columns above the table, or with + Add a row and + Add a column below
  it, and resize it on the same grid, which marks the cells with text and never removes
  them; the grid takes the arrow keys and Enter too. Enter goes to the cell below, adding a
  row after the last, ↑ and ↓ move between rows, and the format buttons work in cells. The
  first row is the header row unless turned off. Exports style tables to fit each template,
  leaving out empty rows and columns; Markdown gets a table, and WordPress a core table
  block, which the VoyageLight theme styles.
- Table column widths: drag the line between two columns, or Tab to it and use ← and →;
  double-click it, or Fit columns to their text in a cell's menu, to let the columns fit
  their text again. Exported pages keep the widths, and so do WordPress posts under the
  VoyageLight theme or the Picasso Places plugin, which draw them from the table block.
- Text color in Stories: the A button among the format buttons gives the selection red,
  orange, green, blue, purple or gray, or takes its color away. Each color has a lighter
  shade for dark pages: exported pages switch with the reader's system and the Photo Essay
  always uses it, WordPress posts get Gutenberg's own inline color, which the VoyageLight
  theme lightens in dark mode, and Markdown gets an HTML span.
- YouTube video blocks in Stories: paste a video's address from youtube.com or youtu.be,
  starting where its t= says, and add a caption. The editor and exported pages show a card
  for it that plays the video on YouTube, and fetch nothing, so pages still work offline
  and in the preview; Markdown links to it, and WordPress posts embed YouTube's player,
  which the VoyageLight theme and the Picasso Places plugin start where the address says.
  Export and publishing point out blocks whose address isn't a YouTube video's.
- Video blocks in Stories: add one of the trip's videos from the + or / menu, or with Add to
  Story, and play it in place with sound. Drag the two handles on the timeline under it, or
  use ← and →, to choose the part the Story shows; the video shows the exact frame and time
  where a handle is as it is dragged. Drag along the timeline, or play and pause, to find a
  moment, and the start and end buttons make the part start or end there. Exported pages play that part in the
  browser's own player, made with FFmpeg into an H.264 MP4 of at most 1080p without where it
  was taken, and Markdown links its first frame to it. WordPress posts get it as a core video
  block, uploaded as it is read from disk so a long video never fills memory; a site that
  refuses it as too large stops the save and says how large it was. Parts already made or
  uploaded are reused.
- A Story can have its own dates: New story's For some dates… chooses a first and last
  date, typed or picked in the calendar, to start blank or with their photos, and Dates
  under the byline changes them later; left empty, the Story is about the whole Trip.
  Add photos… then shows the photos on those dates first, by their Day's date or else by
  when they were taken, so it works before the Trip has Days, with All days or one Day a
  choice away. The dates under the title, in the editor, preview, export and WordPress,
  are the Story's own (⚙ Show the story's dates). Trip packages keep each Story's dates.
- The calendar beside a date zooms out: click the month's name to see the
  year's months, and click the year to see a decade of years. Picking a year shows its
  months and picking a month shows its days, and ‹ › turn a month, a year or ten years.
- After a Story is exported, its bar says Exported, which opens the folder, and Changed
  since the export once the Story or one of its photos changes, which exports it again.
- Suggest days and Suggest places show how many photos' times they have read, with
  Cancel; times already read are kept, so the next run reads only the rest.
- Frame a Story's cover: choose a shape, fixed or free to drag to any shape, and the
  part of the photo it shows, for that Story only. Preview, export and WordPress use the
  framed cover; the photo, its edits and its other uses stay whole. The Story photo picker
  can show only starred photos or those not in the story yet, and marks photos already used.
- In the Story editor, actions sit on what they act on, without right-click menus: the
  cover's frame, Frame cover… and Remove cover on its corner; Use as cover and, in a
  gallery or grid, ✕ to remove on a photo's corner; a block's own tools, grouped, above
  it. These bars also show while the keyboard is on the photo, and the photo that is the
  cover is labelled.
- A calmer Story editor: Add cover… above the title picks the cover from the story's
  photos; the top bar has ↶ ↷, Saving…/Saved, a Draft/Finished status to click, ⚙ for the
  template and the trip's dates, and one Publish menu with Export… and Publish to
  WordPress…; text styles show only on the block being written in; `# `, `## ` and `---`
  make a heading, subheading or separator; Cmd/Ctrl+Shift+↑/↓ moves a block and
  Cmd/Ctrl+D duplicates it; an empty story offers Start writing, Add photos and Add a
  route map.
- The Story editor's toolbars share one design: the top bar, a block's tools, the bars on
  photos and the cover, cover framing and the photo strip's filters have the same
  borderless buttons, icons, dividers and rounded bars, with Publish as the one filled
  button and the strip's filters as chips. The page matches them. The + menu, Add below
  and an empty story's beginnings offer blocks in the same rows as the "/" menu, each
  with its mark. The empty cover, a grid's empty places and a route map with no track
  share one outlined look. Buttons inside blocks are borderless, with "+" actions in the
  accent colour. Menus, chosen blocks and empty places have the same rounded corners.
  The gaps between blocks are named for screen readers, an empty story no longer shows
  two ways to start writing, and Introduction and Conclusion are named only once written in.
- In the Story editor, Escape closes the innermost thing open before letting go of the
  block. That is the "/" menu (the words and caret stay), framing the cover (like Cancel),
  the cover's photo choices or the photo strip. A pointer resting over the "/" menu no
  longer overrides ↑ and ↓, and block menus widen to fit longer translations.
- The user guide, in English and Traditional Chinese, has a Trips and Stories chapter:
  making Trips, Days and reviewing times, Places, tracks and resources, Trip search
  words, Similar photos, writing Stories, templates, preview and export, publishing to
  WordPress, and moving, archiving and deleting Trips.
- Suggest trips… on the Trips page groups the library's photos, or those taken between two dates, by the days they were taken,
  with each group's folders, cameras and locations, and camera clocks that were off can be moved for the grouping, and makes a Trip of one through New trip.
- Places in a Trip: Suggest places groups its located photos by distance and time, and each
  Place can be named, in the local language too, given notes, reordered, and shown on its own;
  named Places stay when suggesting again. Photos without GPS are placed by the Trip's tracks,
  in its time zone, without pinning them.
- Edit place can look up a Place's name online, once Look up place names online is turned on in
  Settings → Map. Only the position, rounded to about 100 m, is sent to OpenStreetMap Nominatim,
  only when you press Look up name, and answers are kept on this computer.
- Resources in a Trip: keep documents, links, notes and track files with it, open them from the
  Trip, and locate a file that moved. Each stays private unless you allow it to be published.
- A Trip's photos can be narrowed to those without a caption, and the Library search finds
  photos in no Trip with is:notrip, or in one with is:intrip.
- Search finds photos by Trip, Day, Place and Story with trip:, day:, place: and story:, and
  those whose Trip time needs review with is:review.
- Stories can be shown as a Photography Journal, Travel Diary, Travel Guide (with a list of
  sections) or Photo Essay, picked in the Story's header; the preview and export follow it.
- Practical info and Link blocks in Stories, in exports and WordPress posts; a Link can be filled
  from the Trip's links that may be published. Export and publishing warn about small photos,
  and export about a Story without a cover.
- Similar photos… in a Trip suggests groups of photos taken close together that look alike, such
  as bursts, with adjustable time and likeness; a group can be selected, and nothing is deleted
  or starred.
- Adding photos to a Trip first says how many have a location, are in another Trip, have no
  date, or may be copies of another.
- Publish a Story to your own WordPress site from the Story's ⋯ menu. Connect sites in
  Settings → Publishing with an Application Password, kept in the system's password store.
  The dialog shows the site, the post, categories and tags read from the site, new ones added there from the dialog, the photo size
  (Standard web or Low resolution), whether to keep camera details, a photo preview and the
  post's state. Photos never carry their location; each new upload carries its description and is named for the Story and the photo's file.
  The saved post opens in the site's editor at the address WordPress gives itself, where the
  browser stays signed in, even when the site was connected as 127.0.0.1 rather than localhost;
  Day posts link to each other at the address WordPress gives its pages.
- A Story is saved as a draft unless you choose to publish it; publishing first confirms what
  readers will see, at once or at a date and time in the site's time zone. A Summary in the dialog lists what saving will change on the site. A Story with Days can go out as an index post and one post per Day, linked to each other. Later saves update the same post. A post edited on the site is never
  overwritten without your choice, and a post Picasso has no record of is found before another
  is made.
- Uploads of the same bytes are reused, interrupted or lost requests are recovered without
  duplicates, safe requests are retried with backoff, and each job is kept under History.
- Photos and videos a saved post no longer shows are offered for deletion from the site's media
  library: a window opens after the save, listing them to tick, with Delete from site and Keep.
  Only Picasso's own uploads that no other Story's post uses are offered, and any still shown
  in another post or page on the site is kept.
- Publishing can show a Story's Places: off until ticked, with Places to leave out, exact or
  to about 1 km, and named in the confirmation; Day posts show their Day's Places. A site with
  the VoyageLight theme or the Picasso Places plugin shows them on its own map; with any other
  theme they go at the end of the post, as a map picture with numbered pins and a list linked
  to OpenStreetMap. Link to the trip's Journey makes a Journey page for the Trip and links each
  post to it; the dialog reads what the site supports, and a site without Journeys saves the
  posts without one instead of stopping.
- Picasso Places, a WordPress plugin in `wordpress/picasso-places` built by `make theme`, gives
  any theme the VoyageLight theme's place fields, Journeys, editor boxes and maps.
- Geotag from GPS track takes several tracks at once, lists the tracks beside the folder,
  and can use photos that have GPS, such as a phone's, in place of a track. Check shows
  which photos would get a place before anything is written, and names a camera time zone
  that would place more of them. A Trip's Tracks row has Geotag photos… for its own photos
  and tracks. `picasso geotag` takes several tracks, or `--from-photos`.
- For developers: `make bench` also times a 10,000-photo Trip over 365 Days, with the median
  and 95th percentile of the Trips view's queries and of the window's frames while
  scrolling that Trip, and exporting and publishing a 300-photo Story, and tests
  cover a photo changing during an export, a folder that refuses writing, a failed write,
  a 20-photo export with edited JPEG and raw photos, an edit made while exporting, a new
  upload when the photo size changes, the bytes sent at each upload size, saving a new draft beside an edited post, a
  library read while it is being written, and a file that never answers when it is scanned or opened.
  A test draws the library, the Trips page, a Trip, a Story, the Geotag dialog for a
  folder and for a Trip, and Publish to WordPress with its Places at the default and smallest
  window sizes, at 1× and 2×, in light and dark, and fails on a control with no name for
  screen readers or one past the window's edge; it also checks that Tab reaches the
  controls by name.
- An optional WordPress theme for travel sites, VoyageLight, in `wordpress/voyagelight`:
  `make theme` builds the ZIP to upload. Its start page and pages are in English, or in
  Traditional Chinese when the site's language is 繁體中文. Its fonts are part of it, and
  maps load only when a reader asks. Photos sent with Keep camera details show them under
  the photo. Picasso still publishes to any theme.
- `make appimage-docker` builds the Linux AppImage with only Docker installed, in an
  AlmaLinux 8 container as CI does, so it runs on RHEL 8.4 and newer from any build machine.
- More ways to sort the Library: Sort by Size, largest first, is in the sort list with the
  date and name orders, and its More sorts submenu has Sort by Size, smallest, Sort by Date
  modified, newest or oldest first, and Sort by File type, which goes by the extension and
  then the name. Sorted any way but by date, the photos are one list with their names, and
  dragging the scroll bar shows the size, the day changed, the file type or the name in view.
- Stacks in the photo grid: turn on Stack photos taken within, with how many seconds apart, or
  Stack look-alikes, beside Edited only, to show photos taken one after another, such as a
  burst, as one tile with how many photos it holds; photos taken together that look very
  different, such as a sign and then the view, stay apart. Click the number to open the stack
  in place and again to close it. Look-alikes are photos taken the same day that look alike;
  Picasso finds how each looks from its thumbnail in the background. Stacks show when sorted by
  date, the settings are kept, and nothing in the library changes.

### Changed

- Picasso checks large folders much faster when it starts, above all on network drives:
  subfolders unchanged since the last complete scan are passed over instead of having each
  file checked. FAT and exFAT drives, which don't always mark a folder changed, still have
  every file checked, and F5 checks every file anywhere. Busy spinners redraw about 15 times a second
  instead of at the display's full rate, so a long scan takes far less CPU.
- CI runs daily at 17:00 Taiwan time instead of on every commit or pull request, selecting
  checks from changes since the last successful daily run. Rust changes run Linux x64
  formatting and tests; docs, WordPress and guides use their own checks, and dependencies
  are audited every day. Daily runs never build packages: only tags and manual runs build
  and test them on every platform.
  A final CI checks result rejects failed, cancelled or unexpectedly skipped work;
  docs-only runs retain bilingual document checks without compiling Rust.
- Exporting and publishing a Story render three photos at a time, as exporting photos
  from the Library does: about three times faster, for more memory while they run.
  Publishing a Story again doesn't render the photos the site already has, unless
  their file or edit changed since they were rendered while Picasso was open.
- A Story is saved as one change, so a save that fails keeps nothing and Try again
  saves it as it was. What an export or a publishing job cut short by a crash had
  staged is removed by the next one, and a publishing job cut short shows in History as stopped
  before it finished, with the photos that reached the site. Suggest days makes its Days
  and places the photos as one change, so one that fails leaves the Trip as it was, and
  takes less than half the time.
- The Trips pages read the library again only after it changes, instead of on every
  frame they draw. The READMEs describe Trips, Stories and WordPress publishing, and
  list them in what backups keep.
- Rename files… reads the folder on another thread, so a large folder doesn't hold up
  the window; Rename and Undo wait until it has been read.
- Local macOS builds are signed with a self-signed `Picasso Development` certificate that
  `make sign-identity` makes once; release builds from CI stay signed ad hoc.
- Reorganized the English and Traditional Chinese READMEs around the project overview,
  features, installation, common workflows, data storage and development. Simplified the
  English wording for readers who use English as an additional language.
- The VoyageLight theme and Picasso Places plugin bring Leaflet with them, so a map fetches
  only OpenStreetMap's tiles, and are easier to use with a keyboard, a screen reader or a
  touch screen: the light and dark button, the header's sub-menus and a loaded map. The
  theme's header turns to the phone menu whenever its links don't fit, and Chinese headings
  keep their own letter spacing.
- Updated both user guides with clearer navigation, separate export and GPS track workflows,
  supported formats, storage locations, backup coverage and troubleshooting steps.
- Expanded the release guide with preparation and verification steps, the complete release
  file list, checksum commands, macOS signing configuration and recovery from failed releases.
  Pushed tags are preserved; corrections that change release contents use a new patch version.

### Fixed

- PNGs saved by older iPhones and iOS apps in Apple's CgBI format, such as screenshots, are
  shown with their true colors instead of being listed as files that couldn't be read. A
  scan tries such files again without waiting a week.
- Excluding a folder while a refresh is scanning it stops the scan reading that folder at
  once, and the scan goes on with the rest. Before, the scan kept reading the folder and
  its subfolders to the end, and put the photos it found there back in the library.
- WordPress publishing now checks recovered posts for remote edits and public status
  before updating them, and finds scheduled posts after a lost response instead of
  creating duplicates.
- Turning off Places keeps sending the clear operation after failed saves. Unlinking a
  Journey clears the post association and its itinerary rows, including for posts split
  by Day, while preserving other stories and manual stops.
- Media cleanup follows nested synced patterns before deleting uploads. Images referenced
  by attachment ID or URL are kept; inaccessible or malformed patterns stop cleanup.
- AppImage startup no longer mixes bundled libxkbcommon-x11 with the system’s
  libxkbcommon, which could crash before showing a window on Ubuntu 22.04.
- AppImage filenames use `x86_64` and `aarch64` without a redundant `linux` label,
  following the AppImage catalog’s naming guidance. Startup checks now require a visible window
  and cover Ubuntu 22.04 with a system libxkbcommon and bundled libxkbcommon-x11.
- WordPress: a password-protected story or Journey no longer shows its places before the
  password is entered, on its page, on the VoyageLight Travel atlas or in the REST API.
  VoyageLight's map pins show titles such as Mom's café as written, not as `Mom&#8217;s café`.
  A Journey line's note can hold a `|`, with the post ID still read from the last column.
  The Journey editor no longer loads every story on the site, and a location a metre from
  the equator or the prime meridian reads back in the editor. Picasso Places now needs
  WordPress 6.4, the first that draws its maps with block themes.
- Screen readers now name the sidebar's items and folders, with their counts and whether
  they are chosen or open; photos in the grid and the tray, by file name; the timeline
  beside the grid, with the month in view; the Help and Settings buttons; the thumbnail
  size slider; the sort menu; and a Trip's lists of days and places. The search field is
  named Search photos instead of by its whole tooltip.
- Scroll bars, such as the one in the Edit panel, sit beside what they scroll instead of over
  it, so the right end of a slider can be clicked and dragged again. The Edit panel's tools
  with sliders (Adjust, Crop, and Mask once it has a mask) and a photo's details, beside the
  Library, in the viewer and in Places, always show theirs, so they keep one width. The Story
  editor's rows of photos to choose from show theirs below the photos. The Library grid and
  the viewer's filmstrip keep their thin bar; the grid's last column now ends before it, and
  its pinned day heading no longer hides the top of it.
- On macOS, an app opened from Finder or the Dock, or a command from some shells, may have
  only 256 files open at once, and the test suite failed with "unable to open database
  file" when it ran out. Picasso now raises its own limit as far as the system allows, up
  to 10,240, so many photos and databases can be open at once.
- At the smallest window size, the Settings button no longer falls off the end of the top bar,
  and a Trip's All stories link moves to the next line whole instead of breaking in two.
- Shortcuts such as S, Delete and F1 no longer stop working once Tab has moved the keyboard
  to a button; they wait only while you type in a text field. On a photo reached with Tab,
  the arrow keys move the selection and the keyboard with it, and Enter opens the photo.
  Help lists Tab and Enter or Space for moving between and using controls.
- Remove from Trip and Remove from Album say on hover how many photos they take out and
  that the photos stay in the library, and in any Story that uses them; Delete album says
  its photos stay. A greyed-out Geotag, Open on a missing resource, and Single photo or
  Gallery for a block that can't be laid out that way say why. The track editor's mark
  for unsaved changes says so on hover and to screen readers.
- An empty photo strip in the Story editor says why: every photo is already in the story,
  none is starred, the day has none, or the Trip has none yet, and which filter to turn off.
  A stopped photo export says how many photos weren't exported. An empty Trip in the
  Library now reads in every language instead of English.
- Trip packages and exported Story folders use names every system can write: characters
  Windows doesn't allow become spaces, names such as CON or AUX get an underscore, and
  photos whose names differ only in case are each written under a name of their own.
- Scrolling quickly through thousands of photos no longer holds on to their thumbnails:
  a long fling through a 10,000-photo Trip could take over 1 GB of memory, and now stays
  under 250 MB.
- The Story editor no longer pauses while it reads the track files of a route map
  for its elevation chart; they are read in the background, and the chart appears when
  they are.
- Quitting while the open Story can't be saved, as on a full disk, no longer loses its
  latest changes without a word: Picasso asks first, with Try again, Keep editing and Quit
  anyway.
- A Story closed while it was being published, then opened and published to the same site
  again, no longer starts a second job beside the first; it waits until the first has
  finished. A preview, export or publishing job left running when its Story was closed no
  longer ends the progress of one started since.
- Renaming, deleting or moving a photo or a folder of photos on disk now shows in the library
  and the folder list while Picasso is open, as soon as the scan lists the change and while it
  goes on reading new photos: moved and renamed photos keep their stars, captions, albums, edits, Trips and Stories, and photos of a
  deleted folder leave the library. An added folder renamed in place is followed under its new
  name, and one deleted or moved away leaves the folder list. A folder on an unplugged drive
  still keeps its photos.
- A zoom lens has one name at every focal length: Hasselblad's "XCD 35-100E@38" and
  "XCD 35-100E@100" are both XCD 35-100E in Statistics and search; the focal length
  stays in Focal lengths. Names already in the library are tidied when it opens.
- One camera now has one name whichever program wrote the file: "NIKON CORPORATION
  NIKON D850" and "Nikon D850" are both Nikon D850 in Statistics, the info panel
  and search. Names already in the library are tidied when it opens.
- Statistics › Cameras and Lenses: opening Other shows up to 12 names at once, with
  the rest scrolling in the list, and the top names show their photo count beside
  the percentage, as the rest do.
- Standardized Traditional Chinese README terminology to match the interface, fixing the
  terminology test that blocked CI on Windows, Linux and macOS.
- Empty library views now offer actions for the current context: clear a search, remove the
  edited filter, return to the library, or rescan a folder. Import is offered for an empty library.
- Star and Unstar in the thumbnail menu apply to the selected photos and show their count.
  Toolbar star actions now follow the primary photo consistently for mixed selections.
- Shared icon buttons provide translated accessibility names and their enabled and selected states.
- The edited-only filter is separate from sorting, remains visible in the browse toolbar, and
  supports every sort order. Statistics and Travel Map clear this filter when opened.
- Clarified documentation about network access, default update checks, original-file handling,
  export filename behavior and the limits of damaged-library recovery.
- Corrected the release guide: a manual workflow run targeting a version tag can publish a
  release. Manual runs targeting branches produce build artifacts without publishing.

## [0.9.5] - 2026-10-27

### Added

- A track editor for GPX, KML, and Polarsteps tracks. A folder's tracks are listed at the top of
  the library grid under **GPS tracks**, each with the shape of its path, its format, and its
  distance; clicking one, or **Edit track** on the right-click menu there or in Places, opens it.
  The editor cleans the track up the way GPXViewer does: it drops points reached faster than the
  speed limit, removes redundant points, merges the points of a stay, and can fill long gaps with
  a curve. The settings and their defaults match GPXViewer's and are in **Settings → GPS tracks**.
  The map fills the window, with the tools, the views (whole track, start, end, highest point),
  and the zoom floating over it, a bar of actions for the selected points, and messages that fade
  away. The panel beside it shows the statistics as tiles, an elevation profile linked to the map,
  and the selected point, with ← and → to step from point to point.
  Points can be moved, added, and removed, singly or with a box selection, with undo and redo;
  flights are drawn dashed and stays get a circle. **Help & Shortcuts** lists the editor's keys
  and opens over it. **Save as GPX…** and **Save as KML…** save a
  copy beside the track, named `-optimized`, with the settings and how long each stay lasted
  inside, so it opens as saved; tracks saved by GPXViewer do too. The original file is never
  changed, and Save won't write over it. Undo going back over a cleanup puts its settings back.
  Unsaved edits are kept a few seconds after each change, so if Picasso quits or stops
  unexpectedly, they are offered back at the next start.
- **Look up heights** in the track editor fills in the heights of a track that has none, such as
  one from Polarsteps, from the free Terrain Tiles on AWS. Only the numbers of the tiles along the
  track are sent, as when showing the map, and a long track is read from coarser tiles so a lookup
  downloads at most about 35 MB. The tiles are kept with the map tiles; points whose tile failed
  can be looked up again, and undo takes the heights off.
- Polarsteps location exports, such as `locations.json`, are read as GPS tracks whatever the
  `.json` file is named. Other JSON files are skipped, and the ones Google Takeout writes beside
  each photo aren't opened at all.
- Places and the Map panel zoom three levels closer, to about 30 m across a hundred points, and
  show a scale bar in the bottom-left corner. Where a map source has no tiles that close, such as
  Esri imagery in some places, the closest tiles it has are enlarged instead of showing a "Map data
  not yet available" picture. Clicking a cluster whose photos were taken at one spot selects them
  rather than zooming further.
- A zoom bar between the + and − buttons of Places and the Map panel, with a stop for each zoom
  level: click or drag along it to go straight to a level. The control fades into the map until
  the pointer comes near it, and shows at full strength while you zoom with a two-finger pinch or
  the wheel.
- Two more CARTO map styles: **Voyager**, colorful and detailed, and **Dark Matter**, a dark map
  that suits the dark theme. **Settings → Map** lists CARTO once, with a style picker for Voyager,
  Positron, and Dark Matter, which share one API key.
- Packages for 64-bit Arm: `picasso-…-windows-arm64.exe` and `.zip` for Windows on Arm, and
  `picasso-…-linux-arm64.AppImage`, `.deb`, and `.tar.gz` for Arm Linux. They are built and tested
  on Arm machines.
- When the library can't be opened, for example after a disk error, Picasso shows a window
  instead of closing: **Try again**, **Restore the backup of …** (the newest one that can be
  read), **Start a new library**, **Open library folder**, or **Quit**. The library that couldn't
  be opened is never overwritten; it stays beside the new one as `picasso-damaged-….db`. Restoring
  and starting over are offered only when the library file itself is damaged, not when it is only
  busy or Picasso isn't allowed to read it.
- **About** and `picasso --version` show the commit a build was made from, and the release notes
  name it too.
- Every package except the bare `.exe` includes `THIRD-PARTY-NOTICES.txt` with the licenses of
  the libraries built into Picasso; the AppImage also carries the licenses of the system libraries
  it bundles. `make notices` writes the file. Each release also carries the source of rawler, the
  RAW decoder, as its license asks.
- The Mac app is signed with a Developer ID and notarized by Apple when the project's signing
  secrets are set up; the release notes say which.
- Documentation: a Quick start at the top of the README, what a backup holds and how to recover
  or move a library, and `docs/DATABASE.md`, `docs/TESTING.md`, `docs/PERFORMANCE.md`, and
  `docs/RELEASING.md`.
- A User Guide in English and Traditional Chinese, `docs/USER_GUIDE.adoc` and
  `docs/USER_GUIDE_zh-TW.adoc`, that walks through Picasso from installing it to recovering a
  library. `make guide` builds each as one HTML file that opens offline, and `make guide-pdf` as
  PDF. Each release carries both PDFs, `picasso-…-user-guide.pdf` and
  `picasso-…-user-guide-zh-TW.pdf`.
- For developers: `make bench` measures scanning, thumbnails, search, and memory on a made-up
  library, and `make bench-check` fails when they pass the limits in `docs/PERFORMANCE.md`.
  `PICASSO_FRAME_STATS=1` prints how long frames take. `make deny` checks the dependencies for
  security advisories and licenses, and `make check-docs` checks links, `make` targets, and
  settings named in the docs. CI runs all three, and installs, starts, and removes the `.deb`.
- `make help` lists the Makefile's targets. New ones: `make ci` runs the checks CI runs, `make test
  T=name` runs only matching tests, `make install` and `make uninstall` put Picasso under
  `~/.local` on Linux, and `make debug`, `make check`, `make lint`, `make run-stats`,
  `make corpus`, `make world-map`, and `make version`.
- Ctrl+C, or **Copy picture** on a thumbnail's right-click menu or the viewer's ··· menu, puts the
  photo on the clipboard with its edits, at up to 4096 px. **Copy path** copies the paths of the
  selected photos, and **Open with default app** opens the file in the system's app for it.
  Ctrl+F jumps to the search box.
- Search words: `type:video`, `type:photo`, `type:raw`, or a format such as `type:jpg`;
  `gps:yes` or `gps:no`; `is:edited` or `is:starred`; `camera:` and `lens:`; `focal:35` or
  `focal:24-70`; and `mp:20-` for the pixel size. A word starting with `-`, such as `-beach` or
  `-type:video`, leaves out what it would find.
- The search box lists your ten most recent searches when you click in it, narrowed to the ones
  that contain what you type; click one, or pick it with ↑ and ↓ and press Enter, to search
  again. They are kept in `settings.json`, and **Clear recent searches** at the bottom of the list
  forgets them.
- Places follows the search, showing and framing only the matching photos, and the search stays
  when going from the Library to Places and back. **Starred only** in its toolbar leaves only the
  starred ones. Clicking a track selects the photos taken along
  it, within 300 m of the path and 14 hours of its times.
- The slideshow fades from one photo to the next and waits for the next to load. **Shuffle**
  (Shift+S) plays the photos in a random order, each once before any comes again.
- **Rename files…** on a folder's right-click menu renames the photos and videos in it from a
  pattern of exiftool keywords, `${DateTimeOriginal}%-03c.%le` with the date format
  `%Y.%m.%d-%Hh%Mm%Ss` by default; click a keyword to add it. A time offset such as `+1:30`
  moves the dates in the names for a camera whose clock was off. Every new name is shown before
  anything changes, a file already named by the pattern keeps its name, no file is renamed over
  another, and if one can't be renamed none are. The photos keep their stars, captions, albums,
  edits, and places, and their `.xmp`, `.aae`, and `.thm` files are renamed with them. Each
  renaming is listed in `.picasso-renames.json` in the folder, so **Undo** puts back earlier
  names one renaming at a time, also after Picasso was closed; a file whose earlier name another
  file has now keeps its name and stays listed.

### Changed

- A new color theme in travel-photo tones: a lagoon-teal accent, warm paper tones in the light
  theme, and a night-sea charcoal in the dark theme, with the same steps in both and text kept
  readable in each. The Travel Map has an aqua sea and stone-colored land, and places with photos
  run from pale gold through amber to burnt amber. The OpenFreeMap sea on Places is the same aqua,
  and places are marked in one coral red on the sidebar, the map pin, and Statistics.
- The bottom bar has one side panel button instead of separate Info and Map buttons; the panel
  opens on the tab it last showed, and I does the same. The thumbnail size slider shows only in
  the views with thumbnails, so not in Places, Statistics, or the Travel Map, which also have no
  side panel button.
- The CartoDB Positron map is now called **CARTO Positron**, after the company's current name.
- **Remove** in **Settings → Folders** and on the folder tree asks first, and says the files stay
  where they are.
- The library records its layout version, and an upgrade from an older version happens in one
  step: if it is interrupted, the library stays as it was and the upgrade runs again next time.
- Sizes use a decimal comma in German, Spanish, French, Italian, and Portuguese, such as 1,5 MB,
  and French units in French, such as 1,5 Mo.
- The Traditional Chinese window calls the library 圖庫 everywhere.
- A release can no longer be published twice under one version, and is published only when all
  twelve packages are there; a problem found later is fixed in the next version.
- Dependencies updated for security advisories in rustls and webpki.

### Fixed

- A large selection, such as the photos along a track in Places, filled the photo tray and pushed
  the buttons at the right of the bottom bar out of the window. The tray now shows as many
  thumbnails as fit, with the count of the rest.
- Removing a folder lost the stars, captions, albums, and edits of its photos at once. They are
  now kept for 90 days, and come back when the folder is added again, even from a new place.
- Making thumbnails held on to about 1 MB of memory for each photo, 4.7 GB for 2,000 photos,
  because the JPEG decoder started threads for every photo. The same run now peaks at 126 MB.
- **Move to trash** counted photos as trashed when their drive was disconnected, so they left the
  library although the files weren't touched. They now stay, with a note to connect the drive, and
  files the trash refuses are reported instead of being counted as trashed.
- An export to PNG or TIFF that failed partway could leave half a file under the final name; like
  JPEG, it is now written in full before it takes the name. Saving an edited copy over the original
  photo through a link or a name in another letter case is refused, as saving to the same path was.
- A backup that couldn't be written left a partial file in the `backups` folder.

## [0.9.4] - 2026-10-25

### Added

- **Statistics** in the sidebar: how many photos and videos there are and how much space they
  take, photos per year with the busiest day, and charts by month, weekday and hour of day. It also
  shows where photos were taken (how many have a location, the top places, and the GPS track
  distance) and which cameras, lenses and focal lengths were used. Clicking a year, the busiest
  day, a camera or a lens shows those photos in the Library; clicking a place shows it on the map.
  The Cameras and Lenses cards list the eight most used; clicking **and N more** lists the rest
  in a scrolling box, and **Show fewer** puts it away. With a search typed in, the page counts only
  the matching photos.
- **Places clusters:** nearby photos merge into one circle sized by how many photos it holds, and
  zooming in splits it into smaller groups and finally single photos. Hovering a circle shows a
  card with the date, folder, count and thumbnails, plus **Open**, **Select these photos** and
  **Zoom in**. Clicking a circle zooms to its photos. New **+** and **−** buttons zoom the map.
- **In this area:** on the Places page the right panel lists the places and GPS tracks the map is
  showing, largest first, with their dates, folders and thumbnails. Hovering a row highlights it on
  the map and the other way round, and clicking a row zooms to it.
- **Travel Map** in the sidebar: a globe or flat world map that colors every country, and the
  states and provinces of the largest countries, where geotagged photos were taken. Places with
  more photos are a deeper color. The side panel counts countries, continents and the next goal,
  shows coverage by continent and lists your countries; clicking a country or a colored place
  shows its photos on the Places map. Statistics has a Travel card with the same totals. The map
  follows only the photos' GPS tags; nothing is marked by hand. Borders come from the public-domain
  [Natural Earth](https://www.naturalearthdata.com) data, built by `scripts/world-map.py`.
- The scan reads each photo's **lens** and **focal length** (35 mm equivalent when the file records
  it). Search also finds photos by lens name. Existing libraries read this once on the next scan.
- Traditional Chinese README (`README_zh-TW.md`).
- **Geotag from GPS track:** right-click a folder and choose **Geotag from GPS track…**, or run
  `picasso geotag <track> <folder> [--offset +01:00] [--dry-run]`. Each photo in the folder and
  the folders below it gets the place a GPX, KML or KMZ track was at when the photo was taken,
  along the track between points up to 30 minutes apart. Photos with GPS from the camera, and
  photos pinned by hand, keep their place.
  The places go to the library and to a `.picasso-geotags.json` file in each folder; the photo
  files stay as they are, and a later scan of a new library reads the places back. The camera
  time zone is optional: without it, each photo's recorded UTC offset is used, else this
  computer's time zone. Videos, and photos that record no capture time and so go by the file's
  modification time, already carry an exact moment and use it as it is. Running again with the
  same track replaces its earlier places.

### Changed

- Thumbnails grow to 320 points, up from 220. A tile larger than the cached thumbnail gets a
  sharper copy decoded for it, which the window keeps in memory, so the thumbnail cache stays
  the same size.
- The Travel Map fills the whole view, with its controls and side panel floating over the map. The
  panel slides away from its header, and a pill brings it back.
- The map moves smoothly. Clicking a country flies to it, a flick keeps the map gliding, the zoom
  buttons ease in and out, and Reset view flies home. The globe glows, has soft shading and turns
  slowly for about 20 seconds after the map opens, until you touch it.
- Clicking a place selects it and shows a card with its photo count, dates, the years you went,
  how many of its states and provinces you've seen, and a Show photos button.
- Year chips above the map show one year of travel at a time. The panel has a progress ring toward
  the next goal, continent chips that filter the country list, and a search box. Each country
  shows the years you went and a bar for its share of your photos.
- Statistics has a new look. A header sums up the library with a sparkline of photos per year, and
  year chips show the whole page for one year at a time. Tiles with icons compare each number with
  the year before. Cover photos mark the busiest day, the longest streak, the busiest month and the
  first photo. An activity calendar shows each day of the year; clicking a day shows its photos.
  Charts have gridlines, grow in when the page opens and show a card on hover, and a grid shows the
  weekdays and hours you take photos. Cameras, lenses, photos and videos, and photos with a
  location are shown as rings. Places are a mosaic of large covers, and the Travel card follows the
  chosen year.
- Release packages include `CHANGELOG.md` and the Traditional Chinese README, and the GitHub release
  notes come from this file.

### Fixed

- HDR HEIF photos from the Hasselblad X2D II showed no camera, lens or focal length, so Statistics
  left them out of Cameras and Lenses. These files attach their EXIF to the gain map rather than
  to the picture; the scan now finds it there. HEIC files already in the library that have no
  camera are read again once on the next scan.

## [0.9.3] - 2026-10-24

### Added

- **Timeline beside the library grid:** years sit where their photos are, months are ticks, and a
  handle marks the part in view. Pointing at it names the month and its photo count; a click
  glides to that month and dragging scrubs through the library.
- The date heading of the day in view stays pinned at the top of the grid while you scroll.
- A check circle on each tile adds the photo to the selection or removes it.
- Pinch on the trackpad to zoom the Places map and the Map panel.
- The Library opens at the photo that was at the top when Picasso last closed.
- `make appimage` builds the Linux AppImage locally, with the same script CI uses.

### Changed

- Grid rows fill the window's width, and file names show over a tile on hover instead of under
  it. Sorting by name still writes them under the tiles.
- Selection actions in the library, the viewer's zoom, rotate and Edit buttons, and the editor's
  undo, redo and compare controls are compact icons, with less used commands in a ··· menu.
- Thumbnails of photos edited with crop, straighten, perspective, corners or flip are rendered from
  the original, so they are as sharp as the others. Edited thumbnails are saved in the thumbnail
  cache and replaced whenever the edit changes, including after undo and Undo all.

### Fixed

- Clicking the filmstrip while editing no longer makes it jump or slide sideways.
- The Info and Edit panels keep their layout while the next photo loads instead of flashing.
- Esc closes an open menu or drop-down without also closing the viewer.

## [0.9.2] - 2026-10-23

### Added

- **GPS tracks:** `.gpx` and `.kml` files in your folders are read by the scan and drawn as colored
  paths under the photo pins, in Places and on the Map panel. Hover a track for its name, date,
  distance and duration, and double-click it to zoom to it. A **Tracks** checkbox turns them off.

## [0.9.1] - 2026-10-23

### Added

- **Duplicates** in the sidebar finds files with identical content and offers the extra copies for
  the trash.
- **Export…** saves the selected photos with their edits as JPEG, PNG or TIFF, at full size or a
  set long edge, in the background.
- **Adjust date…** shifts or sets the date taken of the selected photos without changing the files.
- **Undo** for two minutes after **Move to trash** (Windows and Linux).
- **Transform** tool and sliders: turn a photo by any angle, tilt it in perspective, and drag its
  corners and sides; **HDR** tone mapping with five methods.
- **Map sources** in Settings: OpenFreeMap Liberty (the default, drawn in the app language),
  OpenStreetMap, CartoDB Positron and Esri World Imagery.
- **Backups** of the library, made regularly and restorable from Settings → Storage.
- **Update check** once a day, with **Check now** in Settings.
- **Excluded folders**, **Sort by Name, edited**, and search by date (`2019`, `2019-05`,
  `2019-05-17`).
- Files a scan can't read are listed from the status bar, with **Show in folder** and **Move to
  trash**.
- A photo's stars, caption, albums, pin and edits come back for 90 days if the file returns, even
  under another name.
- The viewer decodes the full-resolution photo when zoomed past the screen size.
- System fonts are used as a fallback for text the built-in fonts can't show.
- **Release packages:** a universal macOS app (Apple silicon and Intel) in a `.dmg` and a `.zip`,
  and a Linux AppImage tested on Ubuntu and RHEL-compatible systems.

## [0.9.0] - 2026-10-22

First release.

- Folder library with a date-grouped thumbnail grid, search, star filter and sorting, a folder tree
  with photo counts, albums, starred photos, and Places, a map of every photo with GPS.
- Info and Map panel beside the grid, and a viewer with zoom, pan, filmstrip, rotate, slideshow and
  video playback (with FFmpeg).
- Photo Tray for working on a selection, albums, captions and stars, and import from
  `.picasa.ini`.
- Background scan with a folder watch, JPEG, PNG, GIF, WebP, BMP, TIFF, HEIC/HEIF, camera RAW and
  videos.
- Non-destructive editor: light, tone curve, color mixer, color grading, detail, crop, masks,
  presets and export.
- Light, dark or system theme, ten interface languages, and Help & Shortcuts.
- Packages for Windows (`.exe` and `.zip`) and Linux (`.deb` and `.tar.gz`).

[0.9.7]: https://github.com/kuopinghsu/picasso/compare/v0.9.6...HEAD
[0.9.6]: https://github.com/kuopinghsu/picasso/compare/v0.9.5...v0.9.6
[0.9.5]: https://github.com/kuopinghsu/picasso/compare/v0.9.4...v0.9.5
[0.9.4]: https://github.com/kuopinghsu/picasso/compare/v0.9.3...v0.9.4
[0.9.3]: https://github.com/kuopinghsu/picasso/compare/v0.9.2...v0.9.3
[0.9.2]: https://github.com/kuopinghsu/picasso/compare/v0.9.1...v0.9.2
[0.9.1]: https://github.com/kuopinghsu/picasso/compare/v0.9.0...v0.9.1
[0.9.0]: https://github.com/kuopinghsu/picasso/releases/tag/v0.9.0
