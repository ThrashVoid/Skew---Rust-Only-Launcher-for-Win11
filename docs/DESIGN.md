# How Skew works

This is the map: what the parts are, which rules hold them together, and the reasons that cannot be read from the code.

## Rules

1. **The taskbar can always be brought back.** Everything that touches it is written so that the program may die on the next line.
2. **Nothing runs when nothing happens.** The program sleeps in `GetMessageW`. There are no frames, no polling for things that can
   announce themselves, and what must be polled (processor load, for example) is polled only while it is on screen.
3. **What moves is moved by the compositor.** The program says where things should end up; Windows' own compositor gets them
   there, on its own thread and at the refresh rate of each screen. A busy program does not make a movement stutter.
4. **What can be decided without Windows is decided in `core`** and has tests.
5. **No guest code in other programs.** No injection, no hooks inside other processes, no changed system files.

## Crates

```
motion   springs; no dependencies            ┐
shapes   colours, palettes, rectangles       ├ MIT or Apache-2.0, usable on their own
compose  glass, text, small moving parts     ┘
core     settings, dates, search, parsers, which button belongs to which window
platform windows, keys, sound, media, network, notifications, taskbar, tray
window   the window of the bigger parts: frame, lists, fields, menus, screen readers
tasks    the task manager
ground   the desktop itself, for when Windows runs without Explorer
shell    state, views, input, and the loop that ties them together
```

`compose` knows nothing about the shell, `platform` draws nothing, and `core` has no Windows in it.

## One screen

Each monitor has a pair of windows covering all of it:

- the **showing** window has no redirection bitmap, holds the tree of visuals and lets every click through;
- the **input** window is invisible and has a region cut to the islands and panels, so clicks elsewhere reach whatever is below.

One pair per screen, however many islands there are, is what makes a pill able to grow into a panel without any window being
resized. With *Floating panels* enabled, the same pair draws the panel separately and leaves the islands in place.
Start always does that (`hangs` in `shell/overlay.rs`): it grows out of its button and goes back into it, wherever that is, and the row stays whole.
Neither window ever takes part in Alt+Tab, Win+Tab or “show desktop”.

Above the painted content come live window pictures from the window manager (`compose/thumbs.rs`).

## Bigger parts

The task manager and others like it are crates with a `run(args)`, started as `skew.exe --tasks`: the same file, another process. One that
crashes takes nothing along, one that is closed gives all its memory back, and the task manager comes up when the dock hangs. For the same
reason the keyboard hook starts it and not the loop.

They share `window`. An `App` draws everything anew when something has changed and announces its lists by the number of their rows; the window
paints only the rows near the view and leaves scrolling to the compositor. What screen readers see is built only once one has asked.

## Changing Windows, and back

`core/debloat.rs` has the list and the order of things: read, write a note, flush, read the note again, change, flush. Undoing goes the other way and deletes
the note last. So an end at any line leaves either nothing changed or a note that is enough. The tests end it at every step, in both directions.

- The notes are in the registry, in the hive they are about (`Software\Skew\Undo`). Removing Skew's settings does not remove them, and the ones for
  the whole computer can only be written by an administrator, so nobody can have the copy with more rights write something else.
- A value that is neither what Skew wrote nor what was there before belongs to somebody else. It stays.
- Keys Skew made go away again when they are empty: for some of them being there is already the setting.
- A change lies in one hive only. So it is done either by the window or by the copy with more rights, never half by each.
- An id is never reused and a value never moves to another one: somebody's note may still be named like that.

## Fast by measurement

`shell/measure.rs` opens every panel eight times, moves the dock and then rests, and writes down times, memory and what was slow.
`scripts/desktop-test.ps1` holds the limits. They go down when Skew gets better, and up only for a reason that is worth its price.

Found that way: DirectWrite loads the font of a script when its first sign is measured, a tenth of a second for a list of languages. So what
needs many scripts is loaded beside the painting (`painter::foresee`).

## Glass

Every island is a glass of its own, as in Smooth, with a gap to the next. A panel is a glass by itself.

A `Glass` is a backdrop, a tint, a rim, a shadow and content. All of them are tied by expressions to **five numbers in one property
set**: x, y, width, height, corner radius. The springs run on those numbers. The parts cannot drift apart while the shape
changes, because none of them has a size of its own.

Three backdrops: *live* (blurred windows behind, from the host backdrop brush), *wallpaper* (a blurred picture painted once, the
cheapest that still looks like glass) and *solid* (also used when Windows is told to show no transparency).

The live backdrop shows what is behind the *window*, never the glass below in the same window. So a menu, which opens over panels, has a second
blur between backdrop and tint that takes care of those (`Glass::over`).

## Themes

`[look] design` picks one of five, and `skew_shapes::design` is the one place for what they are made of: `Palette::of` for colours, `Design::kit` for measures, corners and
typefaces. A view asks for those and otherwise stays the same. Three things are different in kind and have code for each theme: the dock (`views/dock.rs`), Start
(`views/begin.rs`) and the switcher (`views/seats.rs`). `Design::classic()` leads to what was there before.

In the switcher of the themes a place belongs to an app and not to the order of use (`core/seats.rs`, kept in `seats.json`): the hand learns where things are. The keys are
taken by their place on the keyboard, and the letters shown are those of its layout. An app that was away for long gives its seat to a new one when all nine are taken.

The glass of Clear bends at the rim, which the compositor cannot do. So `shapes/lens.rs` works the picture out once, on another thread, from the wallpaper, and only for the
dock while it stands still with no window behind it. As soon as one of that changes, the live blur is back.

## Blocks

The second look (`look.skin`) is decided in `compose`, and views know nothing of it. The painter gets the palette of the look (`Shared::set_skin`) and then
draws boxes without corners, rings and curves out of cells, icons from the icon font as cells, and small square pictures in 16 by 16. A `Glass`
keeps its five numbers, but with no radius, and has a tiled ground, grass and a rim where the backdrop and tint would be. Nothing is blurred, so it costs less.

The tiles are worked out in `shapes/pixel.rs`, and tested for how well text can be read on them. The typeface is loaded only when this look is chosen, and
not for languages it has no signs for.

## Movement

`motion` describes springs by angular frequency and damping, and keeps an exact model of each one that runs. When a movement is
interrupted, the model supplies the position and the velocity at that moment and the next spring starts from there. This avoids asking
the compositor, whose answer would be a frame old.

Measured, because the documentation says otherwise: what the Windows spring animation calls `Period` is `1/ω`, not the time of one
oscillation.

Three things move on layers of their own, so that they never have to know about each other:

- An island sits in a *carrier* (`compose/play.rs`) that takes it over the edge of the screen and back, in a wave that starts at the
  pointer: the island under it sets off at once, the others follow and spread out from there. The pill alone, with news while the dock is away, comes out from below itself.
- An app icon is two visuals. The outer one glides along the bar and grows under the pointer, by an expression; the inner one is squashed by a click
  and hops.
- The highlight of a button is squeezed, and a round light clipped to the button spreads from the click. It is thrown away afterwards.

To put a moving value somewhere *at once*, start an animation of a millisecond (`glass::put`). Stopping the old one and setting the value looks right
and is wrong now and then: the compositor skips a value it believes to be there already, and does not know where an animation has left it.
For the same reason a spring from a value to the same value is not started at all.

If Windows is set to show no animations, values jump and only short fades remain.

## Painting

A view is a function `fn(&mut Ui)`. It draws itself and, in the same pass, records what it is made of: clickable spots with their action and
accessible name, and things that must move (progress, wave, caret, running text). The record is then used for hit
testing, keyboard focus, hover frames and screen readers. There is no tree of widgets that could disagree with the picture.

Everything that changes has a topic (a bit). A message sets bits, and a surface repaints if it cares about one of them. Long lists are
painted in strips, only near what is visible.

Direct2D draws into composition surfaces. The device is WARP, Windows' software rasteriser: the pictures are small and
rarely change, and on the computer this was written on the driver of a hardware device alone took the program from 31 to 110 MB. The blur, the springs and the blending are done by
the compositor on the graphics card either way. The device can be lost at any time, so everything on it can be rebuilt.

Icons are taken straight from the files they are in. The usual way, `IShellItemImageFactory`, leaves every icon it has touched in a list of the shell's, at
256×256 and for as long as the process lives, which made 48 MB for some 230 apps.
A program with no icon in its file is asked for the one its window shows.

## The loop

```
wait → window procedures write events into a queue → events and messages from
threads change the state and set topics → repaint what cares → publish names
for screen readers → wait
```

A window procedure only writes down what happened. Nothing re-enters the program halfway through a change, which is what makes one
mutable `App` possible without locks.

Four things learned the hard way:

- wait in `GetMessageW` with a timer, not in `MsgWaitForMultipleObjects`: the compositor sends out changes from inside `GetMessageW`;
- `GetMessageW` handles *sent* messages without returning, so an event written down there is followed by a posted one;
- the dispatcher queue controller must live as long as its thread;
- do not touch the compositor in a tick that changes nothing, because every touch makes it draw a frame.

Slow work (files, network, icons, sound, media) lives on other threads and answers with messages.

## Keys

The low-level keyboard hook has a thread to itself and only runs a small state machine (`platform/keys.rs`, tested key by key). If the hook did
not return within the time Windows allows, it would be removed without notice, so nothing else may happen there. The machine also compares
its idea of the held keys with the real one, since key releases disappear behind the lock screen and administrator prompts. And a release always
goes where its press went: if Windows saw Ctrl go down and not come up, it would stay down for every program.
Windows takes a hook away without a word once it has answered too late, and then every shortcut would be dead until the next start. So whenever
another window comes to the front, the thread asks whether keys were pressed that never got to the hook, and if so puts it up again. Raw input
would tell at once, but Windows does not call the hook of a process that listens to it while one of its own windows is in front.

Windows opens its own Start when Win is released and no other key came in between, so a key without a meaning is slipped in. While some games
run, even minimised, Windows takes no keys from other programs. That is tried out at every press of Win. If it fails, Windows never hears
that Win is down, and what it would have done with Win+E and the like is done by the shell (`Key::Native`). In a game only Win on its own and Alt+Tab
are taken, everything else stays with Windows.

Not everything that changes the volume is a key. A gesture on the touchpad goes straight to Explorer, which shows its bubble. When that window
appears and the volume changes at the same moment, the window is hidden and the pill speaks instead (`core/bubble.rs`). One without the other is
somebody else's business: a program that sets the volume by itself, or the brightness, which has the same window.

## Handing on the keyboard

Start needs the keyboard, so its window is the one in front when something is launched from it. Windows lets a program we start take over from there,
but takes that right back at the next key, and the release of Enter is one. A browser that is running already never had it. The new window would then
lie on top without the keyboard. So whoever starts something says so (`App::expect`), and the first window that is new, or that flashes because it may
not come forward, is brought to the front by us. If the keyboard has moved on in the meantime, nothing happens. If no window comes, the keyboard
goes back to where it was before Start.

## What was copied

`core/stash.rs` keeps the list, `shell/clips.rs` does everything with it. Pictures are saved the way they were copied, each in a folder
of its own, so that the file can have a name that says something wherever it is dragged to. The folder is named after the
picture, so the same one is never there twice. There is room for 60 pictures and 150 other things; what is kept for good does not count.

Pasting is a short wait rather than an action. The thing goes on the clipboard, the window from before gets the keyboard back, and Ctrl+V is only
pressed once that window has had it for a moment and *every key is up*. An Enter still held down would repeat in the other window, and in a chat that
sends the message. If the window does not come, or runs as administrator, it stays with copying, and the pill says so.

A picture counts as a screenshot if it comes from a program that takes them, or right after the keys for one. It then flies from
the pointer to its place in the pill. While the editor of the Snipping Tool is in front, each stroke copies the picture again;
only the last version is worth keeping, so it replaces the one before.

Windows runs a drag in a loop of its own until the button is let go. That loop has a thread for itself (`shell/take.rs`), which borrows the state of the
mouse from ours, or the bar would stand still for as long. Only copying is offered, so no program can take the file out of the list.
The picture on the pointer is ours: Windows draws one only over programs that ask for it, and none on the way there. It leans back from the way it
goes, and a screenshot that nobody took flies back into the pill.

## Taskbar

1. `hide` writes the current state of the taskbar to `taskbar.txt`, then sets it to hide itself and hides its windows. While the file
   exists there is something to put back.
2. The guard process waits for the main one to end, for whatever reason, and puts it back. It is started by an intermediate process that ends at once,
   so it does not belong to the process tree of the main one and “End process tree” does not reach it.
   If Explorer is down at that moment, the guard keeps trying for ten minutes.
3. If both die, the next start (or `skew --restore`) finds the file.
4. If Explorer restarts, it broadcasts `TaskbarCreated`. The new taskbar is hidden again.

Whoever asks Explorer for something waits for its answer. That is what the thread `taskbar` is for: the interface only ever leaves a
request there and goes on, even if Explorer never answers. On the way out it waits two seconds, and leaves the rest to the guard.

The bar reserves its strip as an ordinary app bar, so maximised windows end above it. A bar that hides by itself reserves nothing.
When our tray host forwards an app bar message to Explorer, it re-allocates the shared `APPBARDATA` block for Explorer's process and
copies Explorer's updated rectangle back, so in-process, elevated, and third-party app bars work without spawning helper processes.

## Without Explorer

A switch in Settings, General, off at first. Explorer with Start and search takes memory that nobody needs while Skew is there. Everything about
it is in `platform/alone.rs`; `shell/alone.rs` decides when, and the crate `ground` is the desktop that is painted instead.

- Nothing is written into Windows. Signing in starts Explorer as ever. Once it is 90 seconds old, so that all programs that start with Windows
  have been started, and none of its folders are open, it is asked to leave the way “Exit Explorer” does. Any sign-in without Skew is a plain one.
- `alone.txt` is written before that. As long as it exists somebody has to bring Explorer back, and `back` can be called at any time, from any process.
- Two processes wait for the dock to end: the guard, and `skew --ground`, which paints the desktop and looks after eight seconds later whether anyone
  has done something. The guard leaves a crashed dock that it starts again, and an update, without Explorer.
- If Explorer comes back by itself, or somebody starts it, it stays until the next start of Skew.
- Apps of Windows such as Settings do not open without a desktop of Windows. `ShellAppRuntime.exe`, a part of Windows 11, is one without a taskbar,
  but it loads Start and search again. So `util::run` asks the ground for it before it opens such an app, and it goes a minute after the last one.
- What Explorer did besides: shortcuts (`keys::ALONE`), keys for the player, the space beside the dock, putting windows away, minimised windows
  without a stub (`hold_minimized`), and three or four fingers on the touchpad. Desktop icons lie in a fixed grid, and nothing can be dropped on the desktop.
- Three and four fingers: `core/swipes.rs` decides what was meant, without asking Windows; `platform/touchpad.rs` reads the touchpad in the process
  of the ground, because the keyboard hook of the dock would suffer; `App::wish` carries it out. What is switched off in the settings of Windows
  stays off. There are no other desktops without Explorer, so sideways always goes through the windows.
- Tests: `scripts/alone-test.ps1` and `scripts/stubs-test.ps1`, on build machines only.

## Hiding

What a screen shows of the bar is one of four things (`Side` in `shell/overlay.rs`): all of it, only the pill, only a panel in the middle
of the screen, or nothing. A pure function decides, from whether the bar is unwanted there (a full-screen window, the setting, a window that
reaches it), whether the pointer called it back, whether something of it is open, and whether the pill has something to say.

- The islands are one row in the middle of the screen. A pill that comes out alone takes the middle itself, and slides to its place in the row
  if the rest of the bar follows.
- With nothing to show, the window is hidden too, so the system can hand the screen to a video or a game directly.
- The input window keeps a thread of two pixels along the edge. Touching it lights up the place at once, and 30 ms later the bar comes out
  from there. It leaves once the pointer is 80 units away.
- What is full screen has the edge to itself, without the thread. A video has buttons down there, and in many games the pointer wanders about
  unseen while the mouse turns the view.
- The space between an island and the edge belongs to the island. The pointer that called the bar is right there, so it already points at something,
  and the edge is easy to hit.
- To notice windows that come close, Skew listens to the end of every move, and to changes of place only from the thread of the window in
  front: listened to globally, they are reported for everything that moves, the pointer included. A look every two seconds catches the rest.

## Moving windows

A preview dragged out of the bar becomes a card of its own (`Overlay::haul`). It follows the pointer without a spring, on every
screen it touches, so between two screens each shows its part. The outline is where the window will go; no outline means that
letting go changes nothing: over the bar, over the place the preview came from, or on the same screen for a maximised window.

`wins::landing` works that out from the window as it is now, and `wins::move_to` does it. An ordinary window keeps its size,
corrected for the scale of the other screen, and its invisible edges do not count. A maximised one has to be restored first:
Windows keeps it on its screen otherwise. Everything is posted, never sent, so a program that hangs cannot take the bar with it.

The live picture is moved, not registered again, or it would blink with every step of the mouse.

## Task manager

`skew --tasks` is a process of its own, so a dock that hangs cannot take it along. It runs above normal priority, because it is needed most when
everything else is starving. `core/procs.rs` turns two looks at the system into loads and groups, `tasks/model.rs` decides what a click does, and
`tasks/view.rs` draws. One call to Windows brings the numbers of all processes, without opening any of them, and nothing is read while the window
is minimised.

- **Ctrl+Shift+Esc is taken by the keyboard hook of the dock and by nothing else.** A registry entry for `Taskmgr.exe` would need an administrator,
  and would leave the computer with no task manager at all if `skew.exe` went missing. This way nothing has to be undone after a crash.
- Ctrl+Alt+Del keeps offering the one from Windows. That one is started as well if ours shows no sign of life within 6 seconds.
- What Windows calls critical is never ended, not even as administrator. The names of core processes count only in their own folder.
  The number of a process can be handed on to another one, so its time of birth is compared before anything is ended.
- Programs with windows are asked to close first, and a second click ends them. Skew itself is told to quit, so that the taskbar comes back.
- *Data* is everything a process reads and writes, on disk, network or elsewhere. Windows tells these apart only for administrators.

## Notification-area icons

Programs send their icons to the window of class `Shell_TrayWnd`. Skew has one of the same name in front of Explorer's, reads each request, and
passes it on unchanged, so Explorer stays up to date and takes over without a gap when Skew ends. The layout of those requests is
not documented by Microsoft; the notes of the [ManagedShell](https://github.com/cairoshell/ManagedShell) project (Apache-2.0) were the source.
The parser accepts any bytes without panicking.

## Limits and faces

Plan limits are read, never asked for. `core/usage.rs` turns each source into the same accounts: the files T3 Code refreshes in
`~/.t3/caches` (only the limits; the rest of those files is left alone), the sessions Codex writes down, what Claude Code hands to its status
line, the history the Claude app keeps of its percentages (without when they start over; that is taken from another reading if one knows), and files or addresses in a format of our own. The same account from two sources is one account, with the newer numbers. An
account T3 Code has not refreshed for a day longer than the others is a leftover and is not shown. Numbers, bars and rings say what is left, unless the settings ask for what is used.

The agents of T3 Code come from its database, `userdata/statev2.sqlite`. It is opened read-only and only for the length of one query (3 ms on a
database of 1.2 GB), because T3 Code replaces the file when it tidies up, and only after its write-ahead log has changed. The query asks for
titles and states, never for messages. `core/agents.rs` decides what they mean, by the rules T3 Code applies itself. A database this does not
understand is the same as none.

Windows gives other programs the words of a notification but not its picture. That is in the original text, which Windows keeps in
`wpndatabase.db`; it is opened read-only, with the SQLite that comes with Windows, and only when there is a new notification. That there is one shows in the size and
the time of that file and its write-ahead log: asking Windows for the list takes several calls into another process for every notification in it, which with
50 of them was all the work an idle Skew did (`core/looks.rs`). If reading ever stops working, the icon of the app
is shown instead.

The same text can say where a click leads. An address that anybody can open is opened; what only the sender understands is not guessed at, and the app
comes forward instead. A message never puts a window away, as a click on the icon does.

## Uninstalling

Windows has a list of apps and a list of uninstallers, and nothing that ties one to the other. `core/removal.rs` does, by the name without its
version, the program the entry shows as its icon, and the folder. A folder that holds several entries proves nothing, and two entries that fit equally
well are none. Then, and for everything without an entry, the menu leads to *Installed apps* in the settings of Windows.

Packages are removed by Windows directly, games by Steam, and the rest by their own uninstaller. Quite a few of those ask nothing, so Skew does, and
names what the entry says: “Git”, not the “Git Bash” that was clicked. As uninstallers copy themselves elsewhere and end at once, the end of the
process means nothing. An app counts as gone when its entry is, and only then do its pins go.

## Updating

`shell/update.rs` does it, `core/release.rs` reads what GitHub says. Skew looks for a new version 40 seconds after it starts and every six hours, and tells about each
version once. It never installs anything by itself.

A release counts if it is neither a draft nor a preview, its number is higher, and it has a file `Skew-Setup.exe` in this repository with a
SHA-256 sum. The sum is the one GitHub works out for every uploaded file, and nothing is run before it matches. It guards against a broken download, not
against somebody who can publish releases here; that would take a signature.

A running program cannot be overwritten, but it can be renamed. So:

1. The setup goes into a folder `skew.update` next to the program and is run with `/S /UNPACK="folder"`, which only puts the two programs in it there.
   The new `skew.exe` has to answer `--version` with `Skew x.y.z`, the version it was announced as.
   A file for another processor, or one that a virus scanner took away, fails here, while nothing has changed yet.
2. The program is renamed to `skew.old.exe`, and the new one takes its place.
3. `skew.old.exe --handover` waits for the running copy to end, starts the new one and watches it for 20 seconds. If it ends badly or has no
   windows by then, the names are changed back, the old version starts, and says what happened.
4. The new copy waits until that is over. Then it puts the `skewfiles.exe` that came with it in place, if its checksum is the one built in, and deletes
   `skew.old.exe` and `skew.update`.

So three things have to stay as they are, because older versions rely on them: the name of the file in a release, `/UNPACK`, and the answer to `--version`.

`scripts/update-test.ps1` tries all of it before anything is published, on a computer that plays GitHub to itself. 0.1.1 and 0.1.2 looked for a file
`skew.exe` instead and need the setup once.

GitHub answers “not found” for a repository that is not public. In that case Skew asks `gh`, GitHub's own command line tool, if it is installed;
it signs in by itself, and Skew never sees a token.

## Store

`core/market.rs` decides, `shell/market.rs` fetches, `platform/trust.rs` asks Windows, and `crates/market` is a tool for the cloud that is not part of
the program. There are two lists, on purpose:

- `core/src/market/apps.toml` says which apps there are and whose releases they come from. It is part of the program.
- `core/src/market/pins.json` says which file was checked, down to its SHA-256 sum. Skew comes with one and fetches a newer one from `main` when the
  store is opened. An entry counts only if its address is a release of the repository the first list names, so whoever got hold of the second list could
  still offer nothing but files the makers themselves have published. An app that is missing from it is not offered.

The workflow `market` makes the second list every week, on throwaway computers: it takes the newest finished release that is at least a week old, compares
size and sum with what GitHub says, reads the signature, lets Microsoft Defender look (after making sure that it finds a harmless test file), and asks whether
GitHub vouches for the build and whether winget has the same file. Then it installs every app once, on a computer without any keys, to see that Windows
lists it under the name we expect. The result is proposed as a pull request.

On the user's computer the file goes to a folder of its own, under a name that cannot be started. It gets its real name when size and sum are right.
Then Windows is told that it came from the internet, which makes the virus scanner look at it and keeps SmartScreen's warning, and the signature is read again,
because a certificate can be taken back later. The installer opens as if it had been double-clicked. Skew never clicks through it, never asks for administrator rights
on its behalf, and deletes the file afterwards. Updating is the same thing again. Removing is up to the uninstaller of the app, as for every other program.

Icons and screenshots are part of the program (`shell/res/store`), so the store opens at once, works without a connection, and tells nobody what is
looked at. They belong to the makers of the apps; [STORE-PICTURES.md](STORE-PICTURES.md) says where each one comes from.

What this does not do: nobody has read the code of these apps. A maker who means harm and is patient would pass, so the store says that it cannot promise anything.

## Files

In `%LOCALAPPDATA%\Skew` (or the folder in `SKEW_HOME`):

| | |
|---|---|
| `config.toml` | settings; a wrong value falls back alone, an unreadable file is kept as `config.broken.toml` |
| `todos.json`, `events.json`, `stash.json`, `screen.json` | your data |
| `stash` | the pictures that were copied |
| `taskbar.txt` | there only while the taskbar is hidden |
| `timer.json` | there only during an update: the timer that was running |
| `update.json` | which version ran last, and which one you have been told about |
| `market` | there only while something from the store is fetched or installed |
| `claude.json` | the last plan limits Claude Code reported |
| `crash.txt` | the last panic, if there was one; it is not sent anywhere |

Every file is written next to the old one and then swapped in, so a power cut leaves either the old or the new version.

## Cutting videos

`crates/cut` reads the table of an MP4, MOV, MKV or WebM file, picks the packets a piece needs, and writes them into a new file with a new table. No picture is
unpacked, so none gets worse, and it is as fast as copying. It knows nothing of Windows.

- Most packets only say what has changed, so a piece can only begin at a key picture. It begins at the one before the mark, and the editor shows what
  comes along with it. It ends at the mark, or at most a few pictures later, where no picture misses another.
- With *Exact cuts* on, a piece begins and ends at the very picture. What lies between the mark and the next key picture is packed anew, everything
  behind it is copied as always. Both are in one file, each with settings of its own. This works for H.264 as phones, cameras and recorders make it;
  other videos begin at a key picture, and the editor says how much too early. With *No re-encoding* nothing is ever packed anew.
- The new pictures are packed by Windows (`skew_play::recode`), on a thread that everything else goes before, a quarter of a second after a mark has
  come to rest. Until somebody saves, they are there, so saving is only copying. If one piece takes more than four seconds, it begins at a key picture.
- MKV and WebM have no table of all pictures, only one of the key pictures. That is all that is read at the beginning, so a film of two hours is open at
  once. The packets themselves are looked for only around the ends of a piece. The new file is one of the same kind. Subtitles and chapters stay behind.
- Pieces that follow each other in the source are saved as one, without a seam.
- Sound comes in packets of some 20 ms, which never fit exactly. Every piece takes up the sound where the clock of the new file is, so what is off never adds up.
- What a phone hid when somebody shortened a video stays hidden at the beginning of the new file.
- The name of the new file is taken before anything is written, and only an unused one can be. The file is written under another name first.
- Skew does not make Windows put a saved file on the disk at once. On a busy disk that took more than a second, and whoever looked at the file had to wait
  as well. Windows does it by itself soon after, as with every copied file. If the power goes before that, the new file may be damaged. The original is never touched.

`cargo test -p skew-cut -- --include-ignored` cuts a dozen kinds of video and has FFmpeg compare every picture with the source. Skew itself has no FFmpeg.

`crates/play` shows videos with what Windows has. The pictures go from the graphics card to the compositor without passing through the program, and
the line over the strip is moved by the compositor. The editor and the viewer share it. Whatever may have to wait for
Windows happens on a thread of the player, so the window answers while the first video is loading. That thread and the one
for small pictures load nothing before there is a video, and then wait for the window to come to rest (`Link::wait_for_rest`), so that both don't want
the disk at once. A window also reads the libraries and the fonts it is drawn with ahead (`ahead.rs` in `crates/platform`): Windows reads them page by page where they are used first, and
with a busy disk one such page once held a window up for three seconds in the middle of drawing; a page of the icon font did it for one second. With `SKEW_SLOW=file` a window and its player note every step over 50 ms there, and where every thread is, what it waits for and which file it reads while the window does not answer; the tests print it. `crates/video` is the editor, a process of its own.

## Looking at pictures and videos

`skew.exe --view [files]` shows pictures and plays videos, in one window and a process of its own. One file brings the others of its folder along, in the
order the file explorer has; several files are shown as they are. `crates/view` holds it all.

- Windows unpacks the files, so every kind it knows works, and what an add-on from its store teaches it as well. If one is missing, the window offers it.
- A picture is unpacked in the size of the window, in the colours it was taken in, the right way up. Zoomed in further, the visible part is read again
  with all its points, so a photo of 100 megapixels costs no more memory than a small one. The next and the previous picture are read ahead.
- Zooming, moving and changing to the next picture are movements of the compositor. The window paints nothing for them.
- The buttons float over the picture on a plate of glass and go when the pointer rests. Then nothing runs at all, except a film.
- Films get their subtitles from an SRT or VTT file with the same name. Where somebody stopped in one of five minutes or more is kept in `watched.json`,
  for the last films only, and goes when Skew is removed.
- Deleting always means the Recycle Bin, and Undo brings the file back. Where there is no bin, nothing is deleted.
- Skew offers itself under *Open with*, and in the page of Windows for default apps. It never makes itself the default: only the person can, over there.

`scripts/view-test.ps1` does all of that on a real desktop.

## The file manager

`skewfiles.exe` is a program of its own, built from `explorer/`, a workspace of its own as well; `explorer/VENDORED.md` says where it comes from and what was
changed. A slow disk or a crash there never touches the dock, and it costs nothing while it is closed. It takes its colour and language from Skew and registers
nothing with Windows.

Everything opens it through `skew.exe --files [path]`, in `crates/files`. If `skewfiles.exe` is missing, the folder opens in File Explorer. So do the Control
Panel and other places that are folders only to Windows.

Folders open in Skew through keys for this user only, and only while Skew runs. When it ends the keys go, and if it is killed its guard takes them away.
They are volatile as well, so Windows forgets them at sign-out. `folders.on` remembers the switch for the next start. What was there before is written down in
`explorer.json` first. Turning the switch off, `--restore` and uninstalling put it back, and also remove keys with our name that no note mentions.

Windows gives these to nobody, so they stay Explorer's: the Open and Save windows of other programs, “Show in folder” from programs that ask Explorer
directly, the Control Panel and other places that are not on a disk.

## Trying things

- `skew --try` starts beside the taskbar and takes no keys.
- `skew --render <view> out.png [light] [pl|ru] [scale=1.5] [wall=picture.jpg]` paints one view with made-up data and no window: `bar`, `home`,
  `month`, `notes`, `start`, `search`, `clips`, `clips-pictures`, `shot`, `quick`, `wifi`, `sound`, `weather`, `switcher`, `settings-look`, `widget-ai`, `pill-timer`, `update`, `updating`…
- `skew --render layers <folder> <view>…` takes views apart: the content without the glass, icons on their own, and `layers.json` with where it all goes.
  Views can have a value there, such as `pill-volume:0.4` or `search:timer 10`. Pictures and the film are put together from these.
- `SKEW_HOME` is the data folder. Two copies with different folders can run at once.
- `SKEW_SCREEN=1` uses that monitor only, counted from 0; `1,2` uses both. `SKEW_TEST=1` is for automatic checks: the program takes neither the focus nor the clipboard.
- `cargo run -p skew-platform --example probe -- <part>` prints what the platform layer sees.

## Left out on purpose

- An assistant to chat with: not before 1.0. It needs keys, a renderer for answers, and a good reason to be in a shell.
- Updates that install themselves: a shell should not restart in the middle of something.
- Replacing Win+Tab and virtual desktops: Windows has no public interface for them.
