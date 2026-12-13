"""Scripted demos. Each scene drives the real editor; nothing is mocked.

Usage: python3 scenes.py SCENE [SCENE ...]   (scenes: hero mouse files find look workspace terminal)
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


def session(name, args="", launch="direct", config="", cols=96, rows=26):
    return Session(name, WORK / name, FERLIE, fixtures.FILES, ferlie_args=args,
                   launch=launch, config=config, cols=cols, rows=rows)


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


def tab_cells(names, index, origin=0):
    """Cells of the name and the close mark of a tab. Every tab reserves room for
    the unsaved marker, so a label is its name plus six cells."""
    col = origin + 1
    for i, name in enumerate(names):
        if i == index:
            return col + 1 + len(name) // 2, col + len(name) + 4
        col += len(name) + 6
    raise IndexError(index)


def header_buttons(cols):
    """Header cells of the Files and Terminal buttons at a given window width."""
    return {"Files": cols - 38, "Terminal": cols - 29}


def hero():
    cols, rows = WIDE
    s = session("hero", launch="shell", cols=cols, rows=rows)
    s.start(WORK / "hero" / "hero.mkv")
    s.wait(0.4)
    s.type("ferlie .", delay=60, pause=0.3)
    s.key("Return", pause=1.0)

    s.caption("`Click` a file in the tree to open it.")
    s.click(8, 10, pause=0.8)                      # server.toml

    s.caption("`Double-click` a word and type. No modes, no setup.")
    s.multiclick(40, 7, 2, pause=0.4)              # the 4 in "workers = 4"
    s.type("8", pause=0.7)

    s.caption("Open a second file. `Drag` its tab to the edge to split.")
    s.click(8, 9, pause=0.9)                       # notes.md
    x, _ = tab_cells(["server.toml", "notes.md"], 1, origin=25)
    s.drag(x, TAB_ROW, 96, 10, dx0=0.5, dx1=0.5, duration=0.8, hold=0.9, pause=0.8)

    s.caption("`Ctrl+J` opens a shell. Run a command and keep typing.")
    s.key("ctrl+j", pause=0.9)
    s.type("bash check.sh", delay=50, pause=0.3)
    s.key("Return", pause=0.5)
    s.click(95, 10, pause=0.3)                     # end of the last bullet in notes.md
    s.key("End", pause=0.1)
    s.key("Return", pause=0.1)
    s.type("- logs:   `relay.log`", delay=50, pause=0.9)

    s.caption("`Ctrl+S` saves. Both files, one window.")
    s.key("ctrl+s", pause=0.7)
    s.click(40, 7, pause=0.3)                      # back to server.toml
    s.key("ctrl+s", pause=1.0)
    finish(s, "hero", hold=1.0)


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


def snap(s, name):
    """Debug aid: FERLIE_SNAP=DIR saves a still of the screen at this point."""
    folder = __import__("os").environ.get("FERLIE_SNAP")
    if folder:
        s.snapshot(Path(folder) / f"{name}.png")


# Workspace scenes use a wider window so two editors and a file tree fit side by side.
WIDE = (104, 28)
FILE_ROW = {"webapp": 4, "src": 5}   # rows of the file tree at the first frame


def workspace():
    cols, rows = WIDE
    s = session("workspace", ".", cols=cols, rows=rows)
    s.start(WORK / "workspace" / "workspace.mkv")
    s.caption("`ferlie .` opens the folder as a tree.")
    s.wait(1.8)
    s.caption("Click a folder to open it. Click a file to edit it.")
    s.click(8, 5, pause=0.8)                       # expand src
    s.click(8, 11, pause=0.9)                      # server.toml (src adds a row)
    s.click(8, 10, pause=0.9)                      # notes.md
    snap(s, "ws1")

    s.caption("`Drag` a tab to the edge to split the editor.")
    names = ["server.toml", "notes.md"]
    x, _ = tab_cells(names, 1, origin=25)
    s.drag(x, TAB_ROW, 96, 10, dx0=0.5, dx1=0.5, duration=0.8, hold=1.1, pause=0.9)
    snap(s, "ws2")

    s.caption("Click either side and type. Each file keeps its own place.")
    s.multiclick(40, 8, 2, pause=0.4)              # the 4 in "workers = 4"
    s.type("8", pause=0.5)
    s.click(95, 10, pause=0.3)                     # past the end of the last bullet
    s.key("End", pause=0.1)
    s.key("Return", pause=0.1)
    s.type("- logs:   `relay.log`", delay=50, pause=0.7)
    snap(s, "ws3")

    s.caption("Drag the divider to give a file more room.")
    s.drag(64, 9, 52, 9, dx0=0.5, dx1=0.5, duration=0.7, hold=0.3, pause=0.8)
    s.drag(52, 9, 66, 9, dx0=0.5, dx1=0.5, duration=0.8, hold=0.3, pause=0.7)

    s.caption("`Ctrl+B` hides the tree.")
    s.key("ctrl+b", pause=1.0)
    snap(s, "ws4")
    finish(s, "workspace", hold=1.2)


def terminal():
    cols, rows = WIDE
    s = session("terminal", "server.toml", cols=cols, rows=rows)
    s.start(WORK / "terminal" / "terminal.mkv")
    s.wait(0.7)

    s.caption("`Ctrl+J` opens a shell in your project folder.")
    s.key("ctrl+j", pause=1.0)
    s.type("bash check.sh", delay=55, pause=0.4)
    s.key("Return", pause=0.6)

    s.caption("Click back into the editor. The command keeps running.")
    s.multiclick(15, 7, 2, pause=0.4)              # the 4 in "workers = 4"
    s.type("8", pause=0.5)
    s.multiclick(18, 8, 2, pause=0.4)              # 1500 in timeout_ms
    s.type("2000", delay=70, pause=0.6)
    snap(s, "tm1")
    s.wait(1.2)
    s.key("ctrl+s", pause=1.0)
    snap(s, "tm2")

    s.caption("`Hide` puts it away. The shell stays alive.")
    s.click(cols - 3, 19, pause=0.9)
    s.click(header_buttons(cols)["Terminal"], 1, pause=1.0)

    s.caption("`New` starts another shell. Switch between them by name.")
    s.click(23, 19, pause=0.8)
    s.type("ls", delay=70, pause=0.3)
    s.key("Return", pause=0.8)
    s.click(14, 19, pause=0.9)                     # open the session list
    snap(s, "tm3")
    s.click(14, 16, pause=1.4)                     # back to Shell 1 and its output
    snap(s, "tm4")
    finish(s, "terminal", hold=1.2)


def screenshot():
    """A still of the workspace for docs/editor.png and the social preview."""
    cols, rows = WIDE
    s = session("shot", ".", cols=cols, rows=rows)
    s.start(WORK / "shot" / "shot.mkv")
    s.wait(0.5)
    s.click(8, 10, pause=0.4)                      # server.toml
    s.click(8, 9, pause=0.4)                       # notes.md
    x, _ = tab_cells(["server.toml", "notes.md"], 1, origin=25)
    s.drag(x, TAB_ROW, 96, 10, dx0=0.5, dx1=0.5, duration=0.6, hold=0.2, pause=0.5)
    s.key("ctrl+j", pause=0.8)
    s.type("bash check.sh", delay=30, pause=0.2)
    s.key("Return", pause=7.0)                     # let the whole run finish
    s.click(80, 7, pause=0.3)
    s.park(cols - 6, rows - 3)
    s.wait(0.4)
    s.snapshot(OUT.parent / "editor.png")
    s.stop()


SCENES = {"hero": hero, "mouse": mouse, "files": files, "find": find, "look": look,
          "workspace": workspace, "terminal": terminal, "screenshot": screenshot}

if __name__ == "__main__":
    for name in sys.argv[1:]:
        SCENES[name]()
