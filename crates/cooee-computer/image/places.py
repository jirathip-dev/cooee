"""Which bot has which place on the display."""

import contextlib
import fcntl
import hashlib
import json
import pathlib
import secrets
import time

from wire import Trouble

RUN = pathlib.Path("/run/user/1000")
WIDE, HIGH, PLACES = 1280, 800, 9
# How far apart the places are: a menu that hangs out of a bot's window must not reach the next place.
STEP = 1600
# What is this near the next place is there already: a pop-up has a frame that sticks out by a pixel.
EDGE = 100
# How long a window has to come to where the browser was told to bring it.
COMES = 1
# How long the owner waits for a tool that the bot is using.
PATIENCE = 40
TAKEN = "The owner is using your screen now. Stop here: they write to you when they are done."
CLOSED = "that bot has no window open"


def mark(bot, what):
    """The file that says `what` of a bot while it is locked. A bot's name can be too long for a file's."""
    return open(RUN / f"{hashlib.sha256(bot.encode()).hexdigest()}.{what}", "w")


def stays(bot, what="here"):
    """Keeps `bot`'s place for it until what this gives is closed: `here` while it is at work, `seen` while the owner has it."""
    here = mark(bot, what)
    fcntl.flock(here, fcntl.LOCK_SH)
    return here


@contextlib.contextmanager
def hold(bot, owner=False):
    """The lock on `bot`'s window while it is used. The bot only tries it, and starts nothing once the owner asked for it;
    the owner waits until what the bot was doing is done."""
    with mark(bot, "asked") as asked, mark(bot, "held") as held:
        if owner:
            until = time.monotonic() + PATIENCE
            wait_for(asked, until)
            wait_for(held, until)
        else:
            try:
                fcntl.flock(asked, fcntl.LOCK_SH | fcntl.LOCK_NB)
                fcntl.flock(held, fcntl.LOCK_SH | fcntl.LOCK_NB)
            except BlockingIOError:
                raise Trouble(TAKEN) from None
            fcntl.flock(asked, fcntl.LOCK_UN)
        yield


def wait_for(lock, until, why="that bot is still busy"):
    while True:
        try:
            return fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            if time.monotonic() > until:
                raise Trouble(why) from None
        time.sleep(0.02)


@contextlib.contextmanager
def placed(bot):
    """What `bot` has on the display, and nobody changes the places meanwhile."""
    try:
        file = open(RUN / "places.json")
    except OSError:
        raise Trouble(CLOSED) from None
    with file:
        fcntl.flock(file, fcntl.LOCK_SH)
        try:
            had = json.load(file)["bots"][bot]
        except (ValueError, KeyError):
            raise Trouble(CLOSED) from None
        yield had


class Places:
    """The places as one bot uses them. Place 0 is spare: the browser's first window is there, and windows of no bot."""

    def __init__(self, bot, browser):
        self.bot, self.browser, self.here = bot, browser, None

    @contextlib.contextmanager
    def held(self):
        """What each bot has, the one that used it last at the end. One process at a time, and what it changes is kept."""
        with open(RUN / "places.json", "a+") as file:
            fcntl.flock(file, fcntl.LOCK_EX)
            file.seek(0)
            text = file.read()
            places = json.loads(text or "{}")
            if places.get("browser") != self.browser.name:
                seen = {bot: {"at": had["at"], "windows": []} for bot, had in places.get("bots", {}).items() if not self.gone(bot, "seen")}
                places = {"browser": self.browser.name, "bots": seen}
            yield places["bots"]
            if json.dumps(places) != text:
                file.truncate(0)
                file.write(json.dumps(places))

    def stay(self):
        """Marks this bot as at work, until this process ends."""
        self.here = self.here or stays(self.bot)

    def gone(self, bot, *marks):
        """Whether nobody keeps `bot`'s place in any of these ways."""
        for what in marks:
            with mark(bot, what) as kept:
                try:
                    fcntl.flock(kept, fcntl.LOCK_EX | fcntl.LOCK_NB)
                except BlockingIOError:
                    return False
        return True

    def take(self):
        """This bot's place, with a new window on it when it has none. Says that window's tab. A place the owner sees stays
        the same bot's, also when its windows are closed."""
        with self.held() as bots:
            self.stay()
            pages = self.pages(bots)
            open_now = {window for _, window in pages}
            closed = [bot for bot, had in bots.items() if not open_now & set(had["windows"])]
            for bot in closed:
                if self.gone(bot, "seen"):
                    del bots[bot]
            if self.bot in bots and self.bot not in closed:
                return None
            at = bots[self.bot]["at"] if self.bot in bots else self.free(bots, pages)
            for window in open_now.difference(*(had["windows"] for had in bots.values())):
                with contextlib.suppress(Trouble):
                    self.move(window, 0)
            bots[self.bot] = {"at": at, "windows": []}
            return self.window(bots)

    def more(self):
        """One more window on this bot's place, which no page of it has to open. Says that window's tab."""
        with self.held() as bots:
            return self.window(bots) if self.bot in bots else None

    def window(self, bots):
        tab = self.browser.call("Target.createTarget", url="about:blank", newWindow=True)["targetId"]
        window = self.window_of(tab)
        self.move(window, bots[self.bot]["at"])
        bots[self.bot]["windows"].append(window)
        return tab

    def free(self, bots, pages):
        """A place of no bot, or else of the bot that has been away the longest, whose windows are closed."""
        taken = {had["at"] for had in bots.values()}
        for at in range(1, PLACES):
            if at not in taken:
                return at
        for bot in list(bots):
            if self.gone(bot, "here", "seen"):
                had = bots.pop(bot)
                for t, window in pages:
                    if window in had["windows"]:
                        with contextlib.suppress(Trouble):
                            self.browser.call("Target.closeTarget", targetId=t["targetId"])
                return had["at"]
        raise Trouble("every screen is in use: try again when another bot is done")

    def there(self, at):
        """Whether this bot has a window open on place `at`. One that its page just opened is brought there first."""
        now, tabs = self.mine()
        return now == at and bool(tabs)

    def own(self, display):
        """This bot's windows, by what the display calls them. Puts what isn't this bot's out of its place."""
        with self.held() as bots:
            pages = self.pages(bots)
            if self.bot not in bots:
                raise Trouble(CLOSED)
            had, open_now = bots[self.bot], {window for _, window in pages}
            whose = {window: bot["at"] for bot in bots.values() for window in bot["windows"]}
            for window in open_now:
                if whose.get(window) != had["at"] and self.over(window, had["at"]):
                    with contextlib.suppress(Trouble):
                        self.move(window, whose.get(window, 0))
            proven = {own: window for own, window in had.get("own", ()) if window in open_now}
            for window in open_now.intersection(had["windows"]).difference(proven.values()):
                with contextlib.suppress(Trouble):
                    if own := self.comes(window, display):
                        proven[own] = window
                    self.move(window, had["at"])
            had["own"] = list(proven.items())
        return proven

    def comes(self, window, display):
        """What the display calls `window`: the browser is told to bring it to a secret spot on the spare place, and the one
        window that comes there is it. No page can know that spot, nor bring a window of its own there."""
        spot = 1 + secrets.randbelow(1000), 1 + secrets.randbelow(HIGH - EDGE)
        self.bring(window, *spot)
        until = time.monotonic() + COMES
        while time.monotonic() < until:
            with display.alone():
                found = [w.own for w in display.shown() if w.own and display.spot(w.own) == spot]
            if len(found) == 1:
                return found[0]
            time.sleep(0.005)
        return None

    def over(self, window, at):
        """Whether any of `window` shows on place `at` or in the room below it."""
        try:
            is_at = self.browser.call("Browser.getWindowBounds", windowId=window)["bounds"]
        except Trouble:
            return False
        return is_at.get("windowState") != "minimized" and is_at["top"] < (at + 1) * STEP - EDGE and is_at["top"] + is_at["height"] > at * STEP

    def mine(self):
        """This bot's place and its tabs."""
        with self.held() as bots:
            pages = self.pages(bots)
            if self.bot not in bots:
                return None, []
            bots[self.bot] = had = bots.pop(self.bot)
            return had["at"], [t for t, window in pages if window in had["windows"]]

    def pages(self, bots):
        """Every tab and its window. A window that a bot's tab opened is kept as that bot's, and moved to its place."""
        pages = list(self.open_now())
        whose = {t["targetId"]: had for t, window in pages for had in bots.values() if window in had["windows"]}
        for t, window in pages:
            had = whose.get(t.get("openerId"))
            if had and t["targetId"] not in whose:
                had["windows"].append(window)
                with contextlib.suppress(Trouble):
                    self.move(window, had["at"])
        return pages

    def open_now(self):
        for t in self.browser.call("Target.getTargets")["targetInfos"]:
            if t["type"] == "page":
                with contextlib.suppress(Trouble):
                    yield t, self.window_of(t["targetId"])

    def window_of(self, target):
        return self.browser.call("Browser.getWindowForTarget", targetId=target)["windowId"]

    def move(self, window, at):
        self.bring(window, 0, at * STEP)

    def bring(self, window, x, y):
        bounds = {"left": x, "top": y, "width": WIDE, "height": HIGH}
        self.browser.call("Browser.setWindowBounds", windowId=window, bounds=bounds)
