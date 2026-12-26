"""Which bot has which place on the display."""

import contextlib
import fcntl
import hashlib
import json
import pathlib

from wire import Trouble

RUN = pathlib.Path("/run/user/1000")
WIDE, HIGH, PLACES = 1280, 800, 9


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
                places = {"browser": self.browser.name, "bots": {}}
            yield places["bots"]
            if json.dumps(places) != text:
                file.truncate(0)
                file.write(json.dumps(places))

    def mark(self, bot):
        """The file a bot at work holds. A bot's name can be too long for a file's."""
        return open(RUN / f"{hashlib.sha256(bot.encode()).hexdigest()}.here", "w")

    def stay(self):
        """Marks this bot as at work, until this process ends."""
        if not self.here:
            self.here = self.mark(self.bot)
            fcntl.flock(self.here, fcntl.LOCK_SH)

    def gone(self, bot):
        with self.mark(bot) as mark:
            try:
                fcntl.flock(mark, fcntl.LOCK_EX | fcntl.LOCK_NB)
            except BlockingIOError:
                return False
        return True

    def take(self):
        """This bot's place, with a new window on it when it has none. Says that window's tab."""
        with self.held() as bots:
            self.stay()
            pages = self.pages(bots)
            open_now = {window for _, window in pages}
            for bot in [bot for bot, had in bots.items() if not open_now & set(had["windows"])]:
                del bots[bot]
            if self.bot in bots:
                return None
            at = self.free(bots, pages)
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
            if self.gone(bot):
                had = bots.pop(bot)
                for t, window in pages:
                    if window in had["windows"]:
                        with contextlib.suppress(Trouble):
                            self.browser.call("Target.closeTarget", targetId=t["targetId"])
                return had["at"]
        raise Trouble("every screen is in use: try again when another bot is done")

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
        pages = []
        for t in self.browser.call("Target.getTargets")["targetInfos"]:
            if t["type"] == "page":
                with contextlib.suppress(Trouble):
                    pages.append((t, self.window_of(t["targetId"])))
        whose = {t["targetId"]: had for t, window in pages for had in bots.values() if window in had["windows"]}
        for t, window in pages:
            had = whose.get(t.get("openerId"))
            if had and t["targetId"] not in whose:
                had["windows"].append(window)
                with contextlib.suppress(Trouble):
                    self.move(window, had["at"])
        return pages

    def window_of(self, target):
        return self.browser.call("Browser.getWindowForTarget", targetId=target)["windowId"]

    def move(self, window, at):
        bounds = {"left": 0, "top": at * HIGH, "width": WIDE, "height": HIGH}
        self.browser.call("Browser.setWindowBounds", windowId=window, bounds=bounds)
