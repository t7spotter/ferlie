"""Scripted demos. Each scene drives the real editor; nothing is mocked.

Usage: python3 scenes.py SCENE [SCENE ...]   (scenes: hero mouse files find look)
"""

import sys
from pathlib import Path

import fixtures
from recorder import Session
from render import render

FERLIE = Path(__import__("os").environ.get("FERLIE_BIN", "target/release/ferlie")).resolve()
WORK = Path(__import__("os").environ.get("MEDIA_WORK", "/tmp/ferlie-media")).resolve()
OUT = Path(__file__).resolve().parent.parent


def pos(text, line, col, top=2):
    """Screen cell of a character: 1-based line, 0-based column."""
    digits = len(str(len(text.split("\n"))))
    return digits + 3 + col, top + line


def session(name, args="", launch="direct", config=""):
    return Session(name, WORK / name, FERLIE, fixtures.FILES, ferlie_args=args,
                   launch=launch, config=config)


def finish(s, name, hold=1.6):
    s.caption("")
    s.wait(hold)
    s.stop()
    (OUT / "share").mkdir(exist_ok=True)
    render(WORK / name / f"{name}.mkv", OUT / f"{name}.gif", mp4=OUT / "share" / f"{name}.mp4")


# ---------------------------------------------------------------------------
# Screen cells of fixed interface elements at the default 96 x 26 size.
MENU = {"File": 74, "Edit": 81, "View": 87, "Help": 93}
MENU_ROW = 1
FIND_REPLACE_ALL = (41, 23)       # "Replace all" button of the Find and replace dialog
APPEARANCE_APPLY = (14, 19)       # "Apply" button of the Appearance dialog
TAB_ROW = 3


def tab_cells(names, index):
    """Cells of the name and the close mark of a tab with no unsaved marker."""
    col = 2
    for i, name in enumerate(names):
        if i == index:
            return col + len(name) // 2, col + len(name) + 1
        col += len(name) + 4
    raise IndexError(index)


def hero():
    T = fixtures.SERVER_TOML
    s = session("hero", launch="shell")
    s.start(WORK / "hero" / "hero.mkv")
    s.wait(0.4)
    s.type("ferlie server.toml", delay=50, pause=0.3)
    s.key("Return", pause=0.7)

    s.caption("`Click` to place the caret. `Double-click` to select a word.")
    s.multiclick(*pos(T, 5, 10), 2, pause=0.3)
    s.type("8", pause=0.5)

    s.caption("`Drag` to select. Cut and paste with the keys you know.")
    s.drag(*pos(T, 16, 0), *pos(T, 17, 0), dx0=0.3, dx1=0.3, duration=0.6, pause=0.3)
    s.key("ctrl+x", pause=0.4)
    s.click(*pos(T, 14, 0), dx=0.3, pause=0.2)
    s.key("ctrl+v", pause=0.8)

    s.caption("`F4` finds and replaces. Matches light up as you type.")
    s.key("F4", pause=0.3)
    s.type("staging", delay=60, pause=0.7)
    s.key("Tab", pause=0.1)
    s.type("production", delay=40, pause=0.4)
    s.key("Tab", "Tab", "Tab", pause=0.3, delay=60)
    s.key("Return", pause=0.8)
    s.key("Escape", pause=0.2)

    s.caption("Open files with live path completion.")
    s.key("ctrl+o", pause=0.2)
    s.type("~/webapp/", delay=50, pause=0.6)
    s.type("d", pause=0.4)
    s.key("Tab", pause=0.3)
    s.key("Return", pause=0.7)

    s.caption("Themes and accent colors, previewed live.")
    s.key("F6", pause=0.5)
    s.key("Right", pause=0.7)
    s.key("Left", pause=0.2)
    s.key("Down", pause=0.2)
    s.key("Right", pause=0.4)
    s.key("Right", pause=0.5)
    s.click(*APPEARANCE_APPLY, pause=0.6)

    s.caption("`Ctrl+S` saves. `Ctrl+Q` quits.")
    s.click(tab_cells(["server.toml", "deploy.sh"], 0)[0], TAB_ROW, pause=0.2)
    s.key("ctrl+s", pause=0.8)
    s.key("ctrl+q", pause=0.3)
    finish(s, "hero", hold=0.8)


def mouse():
    T = fixtures.SERVER_TOML
    s = session("mouse", "server.toml")
    s.start(WORK / "mouse" / "mouse.mkv")
    s.wait(0.5)

    s.caption("`Click` anywhere to place the caret.")
    s.click(*pos(T, 4, 20), pause=0.6)

    s.caption("`Double-click` a word. Type to replace it.")
    s.multiclick(*pos(T, 9, 10), 2, pause=0.5)
    s.type("debug", delay=70, pause=0.6)

    s.caption("`Triple-click` selects a whole line.")
    s.multiclick(*pos(T, 11, 6), 3, pause=0.7)
    s.key("BackSpace", pause=0.6)
    s.caption("`Ctrl+Z` undoes it.")
    s.key("ctrl+z", pause=0.8)

    s.caption("`Drag` to select. `Ctrl+C` copies, `Ctrl+V` pastes.")
    s.drag(*pos(T, 14, 0), *pos(T, 14, len(T.split("\n")[13])), dx0=0.3, dx1=0.5, duration=0.8, pause=0.5)
    s.key("ctrl+c", pause=0.5)
    s.click(*pos(T, 18, 0), dx=0.3, pause=0.3)
    s.key("ctrl+v", pause=0.9)

    s.caption("`Ctrl+Z` undoes. `Ctrl+Y` redoes.")
    s.key("ctrl+z", pause=0.7)
    s.key("ctrl+y", pause=0.8)
    s.caption("`Ctrl+S` saves.")
    s.key("ctrl+s", pause=0.8)
    finish(s, "mouse")


def files():
    s = session("files", "server.toml")
    s.start(WORK / "files" / "files.mkv")
    s.wait(0.4)

    s.caption("Open a file. The path completes as you type.")
    s.key("ctrl+o", pause=0.3)
    s.type("~/webapp/", delay=55, pause=0.7)
    s.type("src/", delay=80, pause=0.5)
    s.type("ma", delay=80, pause=0.3)
    s.key("Tab", pause=0.4)
    s.key("Return", pause=0.6)
    s.key("ctrl+o", pause=0.2)
    s.type("~/webapp/d", delay=45, pause=0.4)
    s.key("Tab", pause=0.3)
    s.key("Return", pause=0.6)

    s.caption("Every file gets a tab. Click to switch, `\u00d7` to close.")
    names = ["server.toml", "main.rs", "deploy.sh"]
    s.click(tab_cells(names, 0)[0], TAB_ROW, pause=0.7)
    s.click(tab_cells(names, 1)[0], TAB_ROW, pause=0.7)
    s.click(tab_cells(names, 2)[1], TAB_ROW, pause=0.7)

    s.caption("`Save as` completes paths too.")
    s.click(MENU["File"], MENU_ROW, pause=0.5)
    s.click(MENU["File"], 6, pause=0.4)
    s.type("~/webapp/", delay=45, pause=0.6)
    s.type("src/relay.rs", delay=55, pause=0.5)
    s.key("Return", pause=0.9)
    finish(s, "files", hold=1.2)


def find():
    T = fixtures.DEPLOY_SH
    s = session("find", "deploy.sh")
    s.start(WORK / "find" / "find.mkv")
    s.wait(0.5)

    s.caption("`Ctrl+F` searches as you type. Every match lights up.")
    s.key("ctrl+f", pause=0.4)
    s.type("staging", delay=140, pause=1.0)
    s.caption("`Enter` jumps to the next match.")
    s.key("Return", pause=0.8)
    s.key("Return", pause=0.8)
    s.key("Escape", pause=0.3)

    s.caption("`F4` replaces. Click `Replace all`, or step through one by one.")
    s.key("F4", pause=0.5)
    s.key("Tab", pause=0.1)
    s.type("production", delay=60, pause=0.6)
    s.click(*FIND_REPLACE_ALL, pause=1.2)
    s.key("Escape", pause=0.3)
    s.caption("`Ctrl+Z` brings the old text back.")
    s.key("ctrl+z", pause=1.0)
    finish(s, "find")


def look():
    s = session("look", "src/main.rs")
    s.start(WORK / "look" / "look.mkv")
    s.wait(0.6)

    s.caption("`F6` opens Appearance. Every change previews live.")
    s.key("F6", pause=0.7)
    s.key("Right", pause=0.9)         # light
    s.key("Right", pause=0.8)         # mono
    s.key("Left", pause=0.2)
    s.key("Left", pause=0.4)          # dark
    s.key("Down", pause=0.2)
    for _ in range(4):                # teal -> blue -> violet -> amber -> rose
        s.key("Right", pause=0.4)
    s.key("Left", "Left", "Left", pause=0.3, delay=200)   # blue
    s.key("Up", pause=0.2)
    s.key("Right", pause=0.6)         # light
    s.click(*APPEARANCE_APPLY, pause=1.2)

    s.caption("The layout adapts as the window shrinks.")
    s.resize(70, 22, pause=1.0)
    s.resize(48, 16, pause=1.1)
    s.resize(96, 26, pause=0.9)
    finish(s, "look", hold=1.2)


def screenshot():
    """A still of the current interface for docs/editor.png."""
    s = session("shot", "server.toml")
    s.start(WORK / "shot" / "shot.mkv")
    s.wait(0.4)
    s.click(*pos(fixtures.SERVER_TOML, 4, 20), pause=0.3)
    s.key("ctrl+f", pause=0.4)
    s.type("staging", delay=50, pause=0.8)
    s.snapshot(OUT.parent / "editor.png")
    s.stop()


SCENES = {"hero": hero, "mouse": mouse, "files": files, "find": find, "look": look, "screenshot": screenshot}

if __name__ == "__main__":
    for name in sys.argv[1:]:
        SCENES[name]()
