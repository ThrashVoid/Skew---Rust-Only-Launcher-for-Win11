# Where this comes from

This folder is a changed copy of [RustyFiles](https://github.com/gelenmedya/rustyfiles) by Özer Güzel (gelenmedya),
version 1.3.5, commit `17ef24f61da98ee1599dec87a037509cf9e68e37`. It is under the MIT licence: see [LICENSE](LICENSE), which
has to stay with every copy, and [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) for its fonts and icons.

It is a cargo workspace of its own, because it needs another edition, other library versions and the MSVC tools.

Left out of the copy: the Mac app, the fuzz targets, the theme gallery, packaging, signing, tools and the documentation.
What Skew changes is in this folder's git history: the first commit is the untouched copy.

## What Skew changed

- Gone: its dock, taskbar, desktop and window switcher, the screen snip, the emoji and clipboard panels, the cursor effects,
  its installer and updater, the donation strips, tips and the shop for add-ons. `crates/rf-app/src/left_out.rs` holds the empty
  stand-ins that the rest still asks for. Settings pages about them stay in the tables of `settings_nav.rs` but are not shown
  (`on_this_system`).
- Sending files to devices nearby is called Skew Send on screen and Ferry in the code. It is off until the user turns it on. On the
  network it keeps RustyFiles' names (`crates/rf-nearby`), so the two can send to each other.
- Settings leaves out the rows few people need (`settings_shown.rs`); they keep their defaults and can be set in `settings.toml`.
- Ready-made looks, roundness of corners, the folders' colour and a blurred background picture are Skew's (`own_look.rs`).
- Its name is Skew Files on screen and `skewfiles` for files, settings, pipes and the registry. The icons are Skew's own
  (`scripts/explorer-marks.py`).
- Colour, theme and language are Skew's (`crates/rf-app/src/skew.rs`), corners are rounder (`crates/rf-ui/src/tokens.rs`).
- Skew's five themes: `crates/skew-table` takes the colours and measures out of `../crates/shapes`, and the letters out of
  `../crates/compose/fonts`, and `crates/rf-app/src/design.rs` puts them over the explorer's own. Classic leaves everything as it was.
  The thin icons (`crates/rf-ui/assets/signs`, Phosphor) are made by `scripts/explorer-signs.py`.
- It registers nothing with Windows. Folders come to it through `skew.exe --files`, as long as Skew runs and the switch is on.
- It keeps no index of all file names and does not stay in the background unless someone turns that on.

Texts are written in Turkish in the code and translated in `i18n_en.rs` and `locales/`, as its author does it.
