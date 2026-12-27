"""One bot's own window in the shared browser."""

import base64
import contextlib
import fcntl
import json
import os
import pathlib
import re
import subprocess
import time

from display import Display
from places import HIGH, RUN, STEP, WIDE, Places, wait_for
from wire import Asked, Browser, Moved, Trouble

HERE = pathlib.Path(__file__).parent
ELSEWHERE = "this isn't the page you looked at last: look again first"
BLIND = "The text was typed, but where can't be told from here: the picture of browser_look shows it."
NO_ENTER = f"{BLIND} Enter was not pressed, for the cursor may be on a button now. If the picture shows it in the right box, use browser_key with Enter."
ELSE = "The box doesn't hold that text as it was given: the page may have cut it, changed it or turned it down."
ELSE_NO_ENTER = f"{ELSE} Enter was not pressed. If what it holds now is right, use browser_key with Enter."
# What holds a page of its own.
FRAMES = ("iframe", "frame", "embed", "object")
ROOM = 12000
STUCK = 5
# How long one waits for the clipboard, and how long the browser may take to paste.
CLIPBOARD, PASTE = 10, 0.4
# How often, and how far apart, a page that is still loading or moving on is asked again.
TRIES, PAUSE = 20, 0.4
# How long a page has to show what it shows under a pointer, or to do what it does with new text.
HOVER = 0.1
KEYS = {
    "Enter": 13, "Tab": 9, "Escape": 27, "Backspace": 8, "Delete": 46, "ArrowUp": 38, "ArrowDown": 40,
    "ArrowLeft": 37, "ArrowRight": 39, "PageUp": 33, "PageDown": 34, "Home": 36, "End": 35,
}


def browser():
    """The browser, started first when it isn't running, and apart from the bot, which may end before it."""
    with open(RUN / "browser.lock", "w") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        for wait in range(60):
            try:
                return Browser()
            except OSError:
                if wait == 0:
                    quiet = {"stdin": subprocess.DEVNULL, "stdout": subprocess.DEVNULL, "stderr": subprocess.DEVNULL}
                    subprocess.run(["setsid", "--fork", "/usr/local/bin/cooee-desktop"], check=False, **quiet)
                time.sleep(0.5)
    raise Trouble("the browser didn't start: try again in a minute")


@contextlib.contextmanager
def clipboard():
    """The one clipboard of the display, for one at a time."""
    with open(RUN / "clipboard", "w") as one:
        wait_for(one, time.monotonic() + CLIPBOARD, "the clipboard is in use: try again in a moment")
        yield


@contextlib.contextmanager
def pasting():
    """The clipboard, and nothing is on it afterwards, whatever went wrong: the browser may be what failed, so the display
    empties it."""
    with clipboard(), contextlib.closing(Display()) as display:
        try:
            yield
        finally:
            display.forget()


def on_display(*does):
    """Runs a program that uses the display itself, and gives what it says."""
    try:
        ran = subprocess.run(does, env={**os.environ, "DISPLAY": ":1"}, stdin=subprocess.DEVNULL, capture_output=True, timeout=10)
    except (OSError, subprocess.TimeoutExpired):
        return b""
    return ran.stdout


class Window:
    def __init__(self, bot):
        self.browser = browser()
        self.places = Places(bot, self.browser)
        self.sessions = {}
        self.tab = self.places.take()
        self.at = None
        self.last = None
        # What the bot was told last: the tab it is on, the tabs by their numbers, and the question a page asks.
        self.on, self.told, self.asked = None, [], None

    def tabs(self):
        """This bot's tabs, the ones known the longest first."""
        self.at, tabs = self.places.mine()
        known = list(self.sessions)
        return sorted(tabs, key=lambda t: known.index(t["targetId"]) if t["targetId"] in known else len(known))

    def session(self, target):
        if target not in self.sessions:
            got = self.browser.call("Target.attachToTarget", targetId=target, flatten=True)["sessionId"]
            self.sessions[target] = got
            self.browser.enable(got, STUCK)
        return self.sessions[target]

    def current(self):
        """The tab that asks something, for it can hold up the others; or a new one the last tab opened; or the one that
        shows. One that doesn't answer stays until the bot leaves it, and is not picked while another shows."""
        tabs = self.tabs()
        if not tabs:
            self.tab = self.places.take()
            tabs = self.tabs()
        new = [t for t in tabs if self.tab and t["targetId"] not in self.sessions and t.get("openerId") == self.tab]
        asking = [t for t in tabs if self.browser.questions.get(self.session(t["targetId"]))]
        fit = asking or new
        if not fit and self.tab in [t["targetId"] for t in tabs] and self.silent():
            return self.session(self.tab)
        fit = fit or [t for t in tabs if self.shows(t)] or [t for t in tabs if self.mute(t)] or tabs
        if self.tab not in [t["targetId"] for t in fit]:
            self.tab = fit[-1]["targetId"]
        return self.session(self.tab)

    def silent(self):
        """Whether the last tab doesn't answer, for a box nobody saw open or because it is stuck."""
        return self.browser.questions.get(self.sessions.get(self.tab)) == {}

    def mute(self, tab):
        return self.session(tab["targetId"]) in self.browser.questions

    def shows(self, tab):
        try:
            return self.run("document.visibilityState", self.session(tab["targetId"]), wait=STUCK) == "visible"
        except Moved:
            return tab["targetId"] == self.tab
        except (Asked, Trouble):
            return False

    def run(self, code, session, **more):
        got = self.browser.call("Runtime.evaluate", session, expression=code, returnByValue=True, **more)
        if "exceptionDetails" in got:
            raise Trouble("the page didn't let that happen")
        return got.get("result", {}).get("value")

    def seen(self):
        """The tab the bot looked at last, if it still shows the same page. Numbers, positions and keys are meant for that one."""
        here = self.current()
        if self.last and self.last[0] == self.tab:
            with contextlib.suppress(Moved):
                if self.private("globalThis.cooee?.look", here) == self.last[1]:
                    return here
        raise Trouble(ELSEWHERE)

    def onward(self):
        """The tab the bot was told it is on, to leave the page there. When that tab closed, the one that shows now may
        hold work the bot knows nothing of."""
        here = self.current()
        if self.on not in (None, self.tab):
            raise Trouble(ELSEWHERE)
        return here

    def told_tab(self, place):
        """The tab the bot was told of by this number. A tab that closes changes the numbers of the others."""
        if not self.told:
            raise Trouble("you haven't seen the tabs yet: look first")
        if not 0 < place <= len(self.told):
            raise Trouble("there is no such tab")
        target = self.told[place - 1]
        if target not in [t["targetId"] for t in self.tabs()]:
            raise Trouble(f"tab {place} has closed since you looked: look again first")
        return target

    def private(self, code, here=None, **more):
        """Runs `code` apart from the page's own scripts."""
        here = here or self.current()
        return self.run(code, here, contextId=self.world(here, more.get("wait")), **more)

    def world(self, here, wait=None):
        frame = self.browser.call("Page.getFrameTree", here, wait)["frameTree"]["frame"]["id"]
        return self.browser.call("Page.createIsolatedWorld", here, wait, frameId=frame, worldName="cooee")["executionContextId"]

    def settle(self):
        """Waits, for a short while, until the page has loaded."""
        time.sleep(PAUSE)
        for _ in range(TRIES):
            with contextlib.suppress(Moved):
                if self.run("document.readyState", self.current()) == "complete":
                    return
            time.sleep(PAUSE)

    def open(self, url):
        url = url.strip()
        if not re.match(r"about:|[a-z][a-z0-9+.-]*://", url, re.IGNORECASE):
            url = "https://" + url
        self.onward()
        if self.silent():
            stuck = self.tab
            self.fresh()
            self.close(stuck)
        failed = self.browser.call("Page.navigate", self.current(), url=url).get("errorText")
        if failed and failed != "net::ERR_ABORTED":
            raise Trouble(f"{url} didn't open: {failed}")
        self.settle()

    def fresh(self):
        """Goes on in a new window: the page on the last tab can't open one."""
        self.tab = self.places.more() or self.places.take()

    def show(self, target):
        self.browser.call("Target.activateTarget", targetId=target)
        self.tab = target

    def close(self, target):
        """Closes a tab, and waits for a short while until it is gone."""
        self.browser.call("Target.closeTarget", targetId=target)
        for _ in range(20):
            if target not in [t["targetId"] for t in self.tabs()]:
                return
            time.sleep(0.1)

    def free(self, leaving=False):
        """Raises what the page asks, if it asks something. A bot that is `leaving` need not wait for a silent page."""
        here = self.current()
        if here in self.browser.questions and not (leaving and self.silent()):
            raise Asked(self.browser.questions[here])

    def answer(self, yes, text=None):
        here = self.current()
        asked = self.browser.questions.get(here)
        if asked is None:
            raise Trouble("the page asks nothing now")
        if asked is not self.asked:
            raise Asked(asked)
        if asked:
            del self.browser.questions[here]
            text = asked.get("defaultPrompt", "") if text is None else text
            self.browser.call("Page.handleJavaScriptDialog", here, accept=yes, promptText=text)
        else:
            self.reply(yes, text)
        self.settle()

    def reply(self, yes, text):
        """Answers with keys, in the window on top, a box from before this chat: the browser lets no later chat answer it."""
        pastes = yes and text is not None
        with pasting() if pastes else contextlib.nullcontext():
            if pastes:
                self.copy(text)
            self.press_top(*(["Control_L a", "Control_L v"] if pastes else []), "Return" if yes else "Escape")
            time.sleep(PASTE)

    def press_top(self, *keys):
        """Presses keys in the bot's window that has them, or else gives them to the one on top first. Each is pressed in one
        go with seeing that this is a window proven to be the bot's, or a question box of one."""
        with contextlib.closing(Display()) as display:
            own = self.places.own(display)
            for key in keys:
                codes = [display.key(name) for name in key.split()]
                for _ in range(TRIES):
                    with display.alone():
                        mine = [w for w in display.shown() if w.own and (w.own in own or display.parent(w.own) in own)]
                        ready = display.focus() in [w.window for w in mine] and not display.grabbed()
                        if ready:
                            display.press(codes)
                        elif mine:
                            display.give(mine[0].own)
                    # The window needs a moment to know that it has the keys, and to do what the last ones say.
                    time.sleep(HOVER)
                    if ready:
                        break
                else:
                    raise Trouble("the browser's window isn't there: look again in a moment")

    def copy(self, text):
        """Copies `text`, to paste it: typed by key, letters that aren't on the keyboard get lost. A browser that comes to it
        too late leaves it, for by then the clipboard was emptied."""
        tab = self.browser.call("Target.createTarget", url="about:blank", hidden=True)["targetId"]
        try:
            there = self.browser.call("Target.attachToTarget", targetId=tab, flatten=True)["sessionId"]
            self.browser.call("Emulation.setFocusEmulationEnabled", there, enabled=True)
            copied = self.run(
                f"""(text => {{ if (Date.now() > {(time.time() + STUCK) * 1000:.0f}) return false;
                const e = document.body.appendChild(document.createElement('textarea'));
                e.value = text; e.select(); return document.execCommand('copy'); }})({json.dumps(text)})""",
                there,
                wait=STUCK,
                userGesture=True,
            )
        finally:
            self.browser.call("Target.closeTarget", targetId=tab)
        if not copied:
            raise Trouble("the text couldn't be put in: try again")

    def listed(self):
        """The list of tabs, when there is more than the one the bot is on. Its numbers hold until the next is told."""
        tabs = self.tabs()
        many = [f"{i}. {t['title'] or t['url']}{' (no answer)' if self.mute(t) else ''}" for i, t in enumerate(tabs, 1)]
        self.on, self.told = self.tab, [t["targetId"] for t in tabs]
        return ["Tabs: " + " | ".join(many)] if self.told not in ([], [self.on]) else []

    def script(self, here, file, *given):
        """Runs one of the scripts beside this one on the page."""
        return self.private(f"({(HERE / file).read_text()})({', '.join(map(json.dumps, given))})", here)

    def outline(self, start):
        """What is on the page, asked again while the page moves on."""
        self.last = None
        for _ in range(TRIES):
            with contextlib.suppress(Moved):
                here, look = self.current(), os.urandom(8).hex()
                got = self.script(here, "outline.js", start, ROOM, look)
                self.last = self.tab, look
                return got
            time.sleep(PAUSE)
        return None

    def look(self, start=0):
        got = self.outline(start)
        if not got:
            return "The page keeps moving on to another one: look again in a moment."
        lines = [f"{got['title']} ({got['url']})", *self.listed()]
        lines += [f"Shows {got['y']} to {got['y'] + got['view']} of {got['high']} pixels.", "", got["text"]]
        if got["left"]:
            lines.append(f"({got['left']} letters more: browser_look with start {int(start) + ROOM})")
        return "\n".join(lines)

    def whole(self, number, start=0):
        """All that one thing on the page holds, which the outline may have cut."""
        text = self.private(f"(e => e?.isConnected ? cooee.whole(e) : null)(globalThis.cooee?.[{number} - 1])", self.seen())
        if text is None:
            raise Trouble(f"there is no {number} on the page now: look again first")
        left = len(text) - start - ROOM
        more = f"\n({left} letters more: browser_look with number {number} and start {start + ROOM})" if left > 0 else ""
        return f"All of [{number}]:\n{text[start : start + ROOM]}{more}"

    def type(self, text, replace, number, enter):
        """Fills in the box with `number`, or the one the cursor is in, and gives what to tell of it. A page can move the
        cursor at any time, so it is looked for right before the text goes in, and before Enter. Where no script can see
        which thing has it, Enter could press a button, and is left to the bot. The same goes for a box that
        doesn't hold what was meant, for Enter would send what it does hold."""
        here = self.seen()
        done = self.fill(here, text, replace, number)
        if not done["set"] and number is not None:
            self.enter(here, number)
            here = self.seen()
            done = self.fill(here, text, replace, number, True)
        if not done["set"]:
            if replace:
                self.command(here, "selectAll")
            elif number is not None:
                self.command(here, "moveToEndOfDocument")
            if not self.typing(here):
                raise Trouble("the cursor left the box, so nothing was typed: look again first")
            self.browser.call("Input.insertText", here, text=text)
        if enter:
            time.sleep(HOVER)
        if done.get("hidden") or enter and self.hidden(here):
            return NO_ENTER if enter else BLIND
        if enter and not self.typing(here):
            return f"{'The text went in.' if self.took(here) else ELSE} Enter was not pressed: the cursor had left the box."
        if not self.took(here):
            return ELSE_NO_ENTER if enter else ELSE
        if enter:
            self.press(here, "Enter")
        return None

    def enter(self, here, number):
        """Puts the cursor in a box without a click, which could press something in it, or the box itself if it becomes a button."""
        self.spot(here, number, "enter")
        self.settle()

    def typing(self, here):
        """Whether the cursor is still in the box that fill.js found."""
        with contextlib.suppress(Moved):
            return self.private("!!globalThis.cooee?.into?.isConnected && cooee.into === cooee.cursor()", here)
        return False

    def took(self, here):
        """Whether the box that fill.js found holds what was meant."""
        with contextlib.suppress(Moved):
            return self.private("!!globalThis.cooee?.took?.()", here)
        return False

    def hidden(self, here):
        """Whether what fill.js found may hide from scripts which thing in it has the cursor: a page in the page, or anything
        with a closed shadow root, which plain elements can have too. A script can't see such a root, but the browser tells."""
        with contextlib.suppress(Moved):
            found = self.browser.call("Runtime.evaluate", here, expression="globalThis.cooee?.into", contextId=self.world(here))
            if thing := found["result"].get("objectId"):
                node = self.browser.call("DOM.describeNode", here, objectId=thing, depth=0)["node"]
                roots = [root["shadowRootType"] for root in node.get("shadowRoots", [])]
                own = node["localName"] in ("input", "textarea")
                return node["localName"] in FRAMES or not own and any(root != "open" for root in roots)
        return False

    def fill(self, here, *given):
        """Sets a box that takes no typed text, such as a date. Gives what fill.js says of it, and whether it is `hidden`
        which thing in it has the cursor."""
        got = self.script(here, "fill.js", *given)
        if "why" in got:
            raise Trouble(got["why"])
        got["hidden"] = not got["set"] and self.hidden(here)
        if "unless" in got and not got["hidden"]:
            raise Trouble(got["unless"])
        return got

    def choose(self, number, option):
        got = self.script(self.seen(), "choose.js", number, option)
        if "why" in got:
            raise Trouble(got["why"])
        self.settle()

    def scroll(self, up, number=None, at=None):
        """Scrolls what is at a number or a place, or in the middle, and gives what to tell of it."""
        here = self.current() if number is None and at is None else self.seen()
        got = self.script(here, "scroll.js", up, at if number is None else self.spot(here, number))
        if "wheel" in got:
            x, y, by = got["wheel"]
            self.browser.call("Input.dispatchMouseEvent", here, type="mouseWheel", x=x, y=y, deltaX=0, deltaY=by)
        self.settle()
        if "wheel" in got:
            return "The page in the page there was told to scroll: browser_look shows whether it did."
        if not got["moved"]:
            return "Nothing moved: what is there is at its end, or doesn't scroll. For another part of the page, say a number or a position in it."
        return f"A part of the page moved {abs(got['moved'])} pixels." if got["part"] else None

    def picture(self):
        try:
            return self.browser.call("Page.captureScreenshot", self.current(), wait=10, format="jpeg", quality=60)["data"]
        except Trouble:
            return None
        except Asked:
            if self.silent():
                return None
            raise

    def display(self):
        """The bot's place as the display shows it: a question box is on no other picture."""
        area = ["-f", "x11grab", "-video_size", f"{WIDE}x{HIGH}", "-i", f":1+0,{self.at * STEP}"]
        shot = on_display("ffmpeg", "-loglevel", "error", *area, "-frames:v", "1", "-q:v", "5", "-f", "mjpeg", "-")
        return base64.b64encode(shot).decode()

    def spot(self, here, number, what="middle"):
        """Where to click the thing with `number`, or what else outline.js says of reaching it."""
        code = f"""(() => {{ const e = globalThis.cooee?.[{number} - 1];
            return e?.isConnected ? globalThis.cooee.{what}(e) : null; }})()"""
        at = self.private(code, here)
        if not at:
            raise Trouble(f"there is no {number} on the page now: look again first")
        if at == "covered":
            raise Trouble(f"the things in {number} cover all of it: use the number of one of them, or a position")
        if at == "under":
            raise Trouble(f"{number} can't be reached: something else lies over it, or none of it shows. Look at the picture, and use what is in the way first")
        return at

    def click(self, number=None, at=None, twice=False):
        """Clicks a number or a place, and gives what to tell of it. A page can show something else as soon as the pointer
        comes, or after the first of two clicks, so each click waits until what it is for is known to be there still."""
        here = self.seen()
        x, y = self.point(here, number, at)
        self.press_at(here, x, y, 1)
        note = None
        if twice and self.stays(here, number, x, y):
            self.press_at(here, x, y, 2)
        elif twice:
            note = "Clicked once only: after that something else was there."
        self.settle()
        return note

    def point(self, here, number, at):
        """Brings the pointer to what is to be clicked. A thing that moves away from it is followed, a few times."""
        for _ in range(3 if at is None else 1):
            x, y = at or self.spot(here, number)
            if at:
                self.private(f"void (cooee.aim = cooee.at({x}, {y}))", here)
            self.browser.call("Input.dispatchMouseEvent", here, type="mouseMoved", x=x, y=y)
            time.sleep(HOVER)
            if self.stays(here, number, x, y):
                return x, y
        raise Trouble("something else came there with the pointer, so nothing was clicked: look again first")

    def stays(self, here, number, x, y):
        """Whether what is to be clicked is still at the pointer."""
        same = f"cooee.at({x}, {y}) === cooee.aim && !cooee.turned(cooee.aim)" if number is None else f"cooee.still(cooee[{number} - 1], {x}, {y})"
        with contextlib.suppress(Moved):
            return self.private(f"!!globalThis.cooee && {same}", here)
        return False

    def press_at(self, here, x, y, count):
        for kind in ("mousePressed", "mouseReleased"):
            self.browser.call("Input.dispatchMouseEvent", here, type=kind, x=x, y=y, button="left", clickCount=count)

    def command(self, here, does):
        """Has the browser do an editing command in the box the cursor is in, wherever that is: also in a page in the page."""
        self.browser.call("Input.dispatchKeyEvent", here, type="rawKeyDown", commands=[does])
        self.browser.call("Input.dispatchKeyEvent", here, type="keyUp")

    def key(self, name):
        if name not in KEYS:
            raise Trouble("the keys are: " + ", ".join(KEYS))
        self.press(self.seen(), name)

    def press(self, here, name):
        key = {"key": name, "code": name, "windowsVirtualKeyCode": KEYS[name]}
        text = {"text": "\r"} if name == "Enter" else {}
        self.browser.call("Input.dispatchKeyEvent", here, type="keyDown", **key, **text)
        self.browser.call("Input.dispatchKeyEvent", here, type="keyUp", **key)
        self.settle()
