"""Makes explorer/crates/rf-ui/assets/signs: the icons of Phosphor Icons (MIT) that the file explorer shows in Skew's themes,
under the names that Lucide's have beside them, which Classic keeps. Needs the package @phosphor-icons/core:
    npm pack @phosphor-icons/core && tar xzf *.tgz && python3 -I explorer-signs.py package"""
import pathlib, re, shutil, sys

# What Phosphor calls it, where the names differ. "=": no such icon, so Lucide's stays.
NAMES = {
    "a-large-small": "text-aa", "activity": "pulse", "arrow-down-to-line": "arrow-line-down", "arrow-down-up": "arrows-down-up",
    "arrow-down-wide-narrow": "sort-ascending", "arrow-left-right": "arrows-left-right", "arrow-up-down": "arrows-down-up",
    "arrow-up-to-line": "arrow-line-up", "at-sign": "at", "badge-check": "seal-check", "battery": "battery-empty",
    "battery-plugged": "battery-charging", "bell-off": "bell-slash", "bluetooth-off": "bluetooth-slash", "calendar-clock": "calendar-dots",
    "calendar-days": "calendar-dots", "case-sensitive": "text-aa", "cast": "screencast", "chevron-down": "caret-down",
    "chevron-left": "caret-left", "chevron-right": "caret-right", "chevron-up": "caret-up", "chevrons-down-up": "arrows-in-line-vertical",
    "chevrons-up": "caret-double-up", "chevrons-up-down": "caret-up-down", "circle-alert": "warning-circle", "circle-check": "check-circle",
    "circle-plus": "plus-circle", "circle-slash": "prohibit", "circle-x": "x-circle", "clipboard-copy": "clipboard-text",
    "clipboard-paste": "clipboard", "cloud-download": "cloud-arrow-down", "cloud-drizzle": "cloud-rain", "cloud-hail": "cloud-snow",
    "cog": "gear", "columns-2": "columns", "columns-3": "square-split-horizontal", "copy-check": "copy", "copy-plus": "copy-simple",
    "diff": "plus-minus", "disc-3": "disc", "ellipsis": "dots-three", "ethernet-port": "network", "external-link": "arrow-square-out",
    "eye-off": "eye-slash", "face-grinning": "smiley", "file-check": "file-text", "file-diff": "file-dashed", "file-down": "file-arrow-down",
    "file-music": "file-audio", "file-pen": "note-pencil", "file-search": "file-magnifying-glass", "file-spreadsheet": "file-xls",
    "file-type": "file-text", "file-video-camera": "file-video", "folder-cog": "=", "folder-down": "folder-open",
    "folder-input": "=", "folder-output": "=", "folder-search": "=", "folder-sync": "=", "folder-tree": "tree-structure", "folder-up": "=",
    "folder-x": "folder-minus", "git-branch-plus": "git-branch", "git-commit-horizontal": "git-commit", "git-compare": "git-diff",
    "git-compare-arrows": "git-diff", "globe-off": "globe-x", "grid-2x2": "grid-four", "inbox": "tray", "languages": "translate",
    "layers": "stack", "layout": "layout", "layout-grid": "squares-four", "layout-list": "list-dashes", "layout-panel-left": "sidebar-simple",
    "library": "books", "list-filter": "funnel-simple", "list-tree": "tree-view", "list-x": "=", "loader-circle": "circle-notch",
    "log-out": "sign-out", "maximize": "corners-out", "maximize-2": "arrows-out-simple", "menu": "list", "message-circle": "chat-circle",
    "message-square": "chat", "mic": "microphone", "mic-off": "microphone-slash", "minimize-2": "arrows-in-simple", "mouse-pointer": "cursor",
    "mouse-pointer-click": "cursor-click", "move": "arrows-out-cardinal", "move-horizontal": "arrows-horizontal", "move-right": "arrow-right",
    "move-vertical": "arrows-vertical", "music": "music-notes", "paintbrush": "paint-brush", "panel-bottom": "=", "panel-left": "sidebar-simple",
    "panel-left-close": "sidebar-simple", "panel-left-open": "sidebar-simple", "panel-right": "=", "panel-right-close": "=", "panel-top": "=",
    "pen-tool": "pen-nib", "picture-in-picture-2": "picture-in-picture", "pin": "push-pin", "pin-off": "push-pin-slash", "plane": "airplane",
    "projector": "projector-screen", "puzzle": "puzzle-piece", "quote": "quotes", "redo-2": "arrow-u-up-right", "refresh-cw": "arrows-clockwise",
    "replace": "swap", "rotate-ccw": "arrow-counter-clockwise", "rotate-ccw-square": "=", "rotate-cw": "arrow-clockwise", "rotate-cw-square": "=",
    "rows-2": "rows", "rows-3": "list", "save": "floppy-disk", "scan-eye": "scan", "scroll-text": "scroll", "search": "magnifying-glass",
    "search-slash": "=", "search-x": "=", "send": "paper-plane-tilt", "server": "hard-drives", "settings": "gear-six",
    "settings-2": "sliders-horizontal", "share-2": "share-network", "shield-alert": "shield-warning", "sparkles": "sparkle",
    "square-arrow-out-up-right": "arrow-square-out", "square-check": "check-square", "square-chevron-right": "=",
    "square-menu": "=", "square-plus": "plus-square", "square-terminal": "terminal-window", "sun-moon": "circle-half", "sunset": "sun-horizon",
    "text-cursor-input": "textbox", "trash-full": "=", "trash-off": "=", "triangle-alert": "warning", "type": "text-t", "undo-2": "arrow-u-up-left",
    "volume": "speaker-none", "volume-1": "speaker-low", "volume-2": "speaker-high", "volume-off": "speaker-slash", "volume-x": "speaker-x",
    "wand": "magic-wand", "wand-sparkles": "magic-wand", "wifi": "wifi-high", "wifi-off": "wifi-slash", "wifi-zero": "wifi-none",
    "wifi-high": "wifi-medium", "window-close": "=", "window-maximize": "=", "window-minimize": "=", "window-restore": "=", "zap": "lightning",
    "zoom-in": "magnifying-glass-plus", "zoom-out": "magnifying-glass-minus",
}

here = pathlib.Path(__file__).resolve().parent.parent / "explorer/crates/rf-ui/assets"
there = pathlib.Path(sys.argv[1])
out = here / "signs"
shutil.rmtree(out, ignore_errors=True)
out.mkdir()
for icon in sorted((here / "icons").glob("*.svg")):
    name = NAMES.get(icon.stem, icon.stem)
    if name == "=":
        # (as thin as the others)
        svg = icon.read_text(encoding="utf-8").replace('stroke-width="2"', 'stroke-width="1.5"')
        (out / icon.name).write_text(svg, encoding="utf-8")
    else:
        svg = (there / "assets/regular" / f"{name}.svg").read_text(encoding="utf-8")
        assert re.search(r'viewBox="0 0 256 256"', svg), name
        (out / icon.name).write_text(svg.strip() + "\n", encoding="utf-8")
shutil.copy(there / "LICENSE", out / "LICENSE-PHOSPHOR")
