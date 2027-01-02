# Skew

A desktop shell for Windows 11 by [ThrashVoid](https://github.com/ThrashVoid), written entirely in Rust. No Electron, no Chromium, no browser engine.

> **[Download Skew 1.0.0](../../releases/latest)**. It passed every test on Windows 11 build machines, but has not been tried on
> many real computers yet. The file is not signed, so Windows may warn before it opens.

Five themes, each with its own dock, Start and Alt+Tab: Graphite, Clear, Daylight, Cove and Classic.

![The dock on a desktop](docs/images/scene-dark.jpg)

| Start | Home | Quick settings |
|---|---|---|
| ![Start](docs/images/start-dark.jpg) | ![Home panel](docs/images/home-dark.jpg) | ![Quick settings](docs/images/quick-light.jpg) |

Drawn by the program itself, with made-up data.

## What is planned

| Build | |
|---|---|
| 1 | The bar, Start, the rescue guard and a first profile. **Done** |
| 2 | Several profiles, quick settings, notifications, clipboard, music controls, updates |
| 3 | Live wallpaper, widgets, themes. Laptop mode with [VoidPad](https://github.com/ThrashVoid/voidpad), which saves energy on battery and puts everything back: **done** |
| 4 | Our own task manager, and debloating that can be undone. **Done** |
| 5 | File manager. **Done** |
| 6 | Video cutter, and a viewer for pictures and videos. **Done** |
| 7 | An app store of checked, popular Rust programs. **Done** |
| 8 | Skew as the whole shell, for those who want it: **new**, a switch in Settings that is off by default |

The order may change, and some of these are made side by side. Windows 11 on x64 comes first. Windows 10 and Linux come later, which is why everything that can be decided without Windows is kept
apart from it.

## Installing

Take `Skew-Setup.exe` from the [newest release](https://github.com/ThrashVoid/Skew---Rust-Only-Launcher-for-Win11/releases/latest): choose a folder, and it adds shortcuts and an
uninstaller. Skew updates itself from Settings, About. Coming from 0.1.2 or older, open the new setup once. To remove Skew, use Installed apps in Windows or
`Uninstall Skew.exe` in its folder.

That folder is `%LOCALAPPDATA%\Programs\Skew` if you have not chosen another. The program in it can do more when it is told to:

```
skew.exe --measure    tries it for half a minute and writes down how fast it is on your computer
skew.exe --tasks      the task manager on its own; Ctrl+Shift+Esc while Skew runs
skew.exe --try        beside the Windows taskbar, no keys taken, nothing hidden
skew.exe              in place of the taskbar
skew.exe --restore    brings the Windows taskbar back, whatever happened
```

Settings live in `%LOCALAPPDATA%\Skew`.

## Your taskbar always comes back

- What the taskbar was like is written down **before** it is hidden.
- A second, tiny process waits for the first. When Skew quits, crashes or is killed, that one puts the taskbar back.
- No system file is touched, nothing is injected into other programs, no administrator rights are needed.

[`scripts/desktop-test.ps1`](scripts/desktop-test.ps1) kills Skew at many moments on a real desktop and checks this for every change.

## Fast, or it does not get in

Every change is measured on a real desktop, and fails when it goes past one of these limits.

| | At most |
|---|---|
| From starting the program to the dock on the screen | 1500 ms |
| From a click to a painted panel, 95 of 100 times | 50 ms |
| The longest a click ever has to wait | 150 ms |
| Processor at rest | 0.3 % of one core |
| Memory after starting, and after opening every panel many times | 30 MB, 45 MB |

These machines have no graphics card, so a normal computer is faster. `skew.exe --measure` tells you about yours.

## What it changes in Windows can be taken back

The debloat tools turn off ads, suggestions, data collection and more. Nothing is switched on by itself, and before you agree you see every value,
as it is and as it will be.

- What was there is written down, and on the disk, **before** anything is changed. Undo puts back exactly that, also after a crash or a restart.
- What somebody else has changed since is left alone.
- Windows Update, Defender, the firewall and everything else that keeps a computer safe are never touched. A test looks for them.
- Removing apps cannot be undone. It has a page of its own, says so, and asks again.

[`scripts/debloat-test.ps1`](scripts/debloat-test.ps1) does and undoes all of it on a real Windows, and ends the program halfway many times.

## Building

[Rust](https://rustup.rs) and the Visual Studio C++ build tools are all that is needed: `cargo build --release`. You do not need either to get
a build: every run of the [ci workflow](../../actions/workflows/ci.yml) has a `skew-x64` file attached.

| | |
|---|---|
| [`crates/motion`](crates/motion) | springs that can be interrupted at any moment |
| [`crates/shapes`](crates/shapes) | colours, palettes from a wallpaper, rectangles |
| [`crates/compose`](crates/compose) | glass, shadows, text and springs on the Windows compositor |
| [`crates/core`](crates/core) | everything decided without asking Windows; unit-tested |
| [`crates/platform`](crates/platform) | windows, sound, media, notifications, network, taskbar |
| [`crates/window`](crates/window) | the window of the bigger parts: glass, lists of any length, fields, menus |
| [`crates/tasks`](crates/tasks) | the task manager |
| [`crates/debloat`](crates/debloat) | turning off what is annoying in Windows, removing apps, and taking it back |
| [`crates/shell`](crates/shell) | the program |

[docs/DESIGN.md](docs/DESIGN.md) explains how it works and why.

## Credits and licence

Skew is made by [ThrashVoid](https://github.com/ThrashVoid).

It is a modified version of [Smooth](https://github.com/fursonek/smooth) 0.6.0, changed since 27 December 2026 ([CHANGELOG.md](CHANGELOG.md)). Its
file explorer is a modified version of [RustyFiles](https://github.com/gelenmedya/rustyfiles) 1.3.5 by Özer Güzel (MIT), see [explorer/VENDORED.md](explorer/VENDORED.md). The
values the debloat tools change were learned from [Win11Debloat](https://github.com/Raphire/Win11Debloat) (MIT). Ideas, but no code, came from
[lite-wallpaper](https://github.com/HM-dev3/lite-wallpaper), [LosslessCut](https://losslesscut.app) and [Drapeo](https://drapeo.dev). None of them has a part in Skew.
The notices of everything built into it are in [licenses.txt](crates/shell/res/licenses.txt).

Free software under the [GNU GPL, version 3](LICENSE). `motion`, `shapes` and `compose` can be used under MIT or Apache 2.0, as in Smooth.
The letters of the blocky look are [Pixelify Sans](https://github.com/eifetx/Pixelify-Sans) by its authors, under the
[SIL Open Font License](crates/compose/fonts/PixelifySans-OFL.txt), with the figures and some letters drawn anew to be read more easily.
The themes use the typefaces [Geist](https://github.com/vercel/geist-font), [Instrument Sans](https://github.com/Instrument/instrument-sans),
[Hanken Grotesk](https://github.com/marcologous/hanken-grotesk), [Onest](https://github.com/simpals/onest) and [Gabarito](https://github.com/naipefoundry/gabarito), all under
the SIL Open Font License, and the signs of [Phosphor Icons](https://github.com/phosphor-icons/core) (MIT). The ground, the grass and the icons of the blocky look are worked out by Skew.
Weather data by [Open-Meteo](https://open-meteo.com), CC BY 4.0. Exchange rates of the European Central Bank by [Frankfurter](https://frankfurter.dev). Windows is a trademark of Microsoft, which has nothing to do with this project.
