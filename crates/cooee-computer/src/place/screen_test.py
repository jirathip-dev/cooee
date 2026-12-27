"""Tests what the owner's hands on a bot's window reach. `screen_test.py <image folder>`; place/tests.rs runs it. The
ones on a real display need the programs of the image: they are skipped elsewhere, and say so."""

import contextlib
import importlib.machinery
import importlib.util
import json
import os
import pathlib
import shutil
import subprocess
import sys
import tempfile
import threading
import time
import types
import unittest

IMAGE = sys.argv.pop(1)
sys.path.insert(0, IMAGE)
import display
import page
import places
import wire

named = importlib.machinery.SourceFileLoader("screen", f"{IMAGE}/screen")
screen = importlib.util.module_from_spec(importlib.util.spec_from_loader("screen", named))
named.exec_module(screen)
STEP = places.STEP
NEEDS = ("Xvfb", "openbox", "chromium", "ffmpeg", "xdotool", "setsid")


DOWN, UP = {"do": "down"}, {"do": "up"}


def move(x, y):
    return {"do": "move", "x": x, "y": y}


def scroll(by):
    return {"do": "scroll", "by": by}


def text(words):
    return {"do": "text", "text": words}


def key(name):
    return {"do": "key", "key": name}


def window(id, top, own=None, high=800, left=0, wide=1280):
    return display.Shown(id, id + 100 if own is None else own, range(left, left + wide), range(top, top + high))


class Glass:
    """Stands in for the display: what shows on it, which window has the keys, and what each window got."""

    def __init__(self, *shown):
        self.windows, self.has, self.menu, self.of = list(shown), 0, False, {}
        self.at, self.got, self.held, self.clip = None, [], False, ""
        # What it tells as it happens, whether the browser answers, and the small windows that are no menus.
        self.told, self.answers, self.tips = [], True, set()

    @contextlib.contextmanager
    def alone(self):
        self.held = True
        yield
        self.held = False

    def shown(self):
        return list(self.windows)

    def grabbed(self):
        return self.menu

    def parent(self, own):
        return self.of.get(own, 0)

    def focus(self):
        return self.has

    def give(self, own):
        self.told.append((display.LOST, self.has + 100, None))
        self.has, self.menu = own - 100, False

    def listen(self, own=None):
        pass

    def happened(self):
        told, self.told = self.told, []
        return told

    def ask(self, own, number):
        if self.answers:
            self.told.append((display.SAID, own, number))

    def spot(self, own):
        return next((w.xs.start, w.ys.start) for w in self.windows if w.own == own)

    def move(self, x, y):
        self.at = x, y

    def button(self, number, down):
        if down:
            assert self.held, "nothing is pressed while others can change the display"
            self.got.append((next(w.window for w in self.windows if self.at[0] in w.xs and self.at[1] in w.ys), number))

    def press(self, codes):
        assert self.held, "nothing is typed while others can change the display"
        self.got.append((self.has, "".join(codes)))

    def key(self, name):
        return name

    def letters(self):
        return {chr(n): [chr(n)] for n in range(32, 127)}

    def sync(self):
        pass

    def forget(self):
        self.clip = ""

    def close(self):
        pass

    def picture(self, top):
        """Each dot has the number of the window there."""
        assert self.held, "what is on a picture is looked at in one go with taking it"
        dots = bytearray(places.WIDE * places.HIGH * 4)
        for w in reversed(self.windows):
            for y in range(max(w.ys.start - top, 0), min(w.ys.stop - top, places.HIGH)):
                wide = min(w.xs.stop, places.WIDE) - w.xs.start
                dots[(y * places.WIDE + w.xs.start) * 4 : (y * places.WIDE + w.xs.start + wide) * 4] = bytes([w.window] * 4) * wide
        return bytes(dots)


    def lists(self, window):
        return window not in self.tips


class Chrome:
    """Stands in for the browser: the windows of the glass, each with one tab of the same number, and who opened it. Of
    `silent` ones it tells nothing, and `stiff` ones don't go where they are told."""

    name = "one"

    def __init__(self, glass, openers):
        self.glass, self.openers, self.silent, self.stiff = glass, openers, set(), set()

    def call(self, method, targetId=None, windowId=None, bounds=None):
        if method == "Target.getTargets":
            of_pages = [w.window for w in self.glass.windows if w.own and w.own not in self.glass.of and w.window not in self.silent]
            return {"targetInfos": [{"targetId": n, "type": "page", "openerId": self.openers.get(n)} for n in of_pages]}
        if method == "Browser.getWindowForTarget":
            return {"windowId": targetId}
        at = next(i for i, w in enumerate(self.glass.windows) if w.window == windowId)
        if method == "Browser.setWindowBounds" and windowId not in self.stiff:
            self.glass.windows[at] = window(windowId, bounds["top"], left=bounds["left"])
        return {"bounds": {"top": self.glass.windows[at].ys.start, "height": 800}}


class Hands(unittest.TestCase):
    """The owner has ann's window, 1, on the first place, and 4 is one it opens; bob's are 2, on the second, and 3."""

    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        for part in (page, places):
            self.addCleanup(setattr, part, "RUN", part.RUN)
            part.RUN = pathlib.Path(folder.name)
        (places.RUN / "places.json").write_text(json.dumps({"browser": "one", "bots": {"ann": {"at": 1, "windows": [1]}, "bob": {"at": 2, "windows": [2]}}}))
        self.glass = Glass(window(1, STEP), window(2, 2 * STEP))
        self.chrome = Chrome(self.glass, {3: 2, 4: 1})
        self.set(places, "COMES", 0.01)
        for name, fake in (("Browser", lambda: self.chrome), ("Display", lambda: self.glass), ("BETWEEN", 0), ("SETTLE", 0), ("PASTE", 0)):
            self.addCleanup(setattr, screen, name, getattr(screen, name))
            setattr(screen, name, fake)
        self.set(page, "Display", lambda: self.glass)
        self.hands = screen.Hands("ann", 1)

    def set(self, part, name, value):
        self.addCleanup(setattr, part, name, getattr(part, name))
        setattr(part, name, value)

    def do(self, *steps):
        return self.hands.all(steps)

    def test_steps_stay_inside_the_window(self):
        for (x, y), there in {(5, 7): (5, STEP + 7), (-9, -9): (0, STEP), (9999, 9999): (1279, STEP + 799)}.items():
            self.assertEqual(self.do(move(x, y)), "done")
            self.assertEqual(self.glass.at, there)
        self.do(scroll(0), scroll(-900))
        self.assertEqual(self.glass.got, [(1, 4)] * 20)

    def test_every_letter_goes_to_the_bots_window_when_another_one_takes_the_keys(self):
        press = self.glass.press

        def stolen(codes):
            press(codes)
            self.glass.has = 2

        self.glass.press, self.glass.has = stolen, 2
        self.do(text("Pass 1!"), key("Enter"))
        self.assertEqual(self.glass.got, [(1, letter) for letter in [*"Pass 1!", "Return"]])

    def test_a_menu_of_another_bot_is_closed_before_it_can_get_a_click(self):
        self.glass.windows.insert(0, window(3, 2 * STEP + 700, own=0, high=500))
        self.glass.menu = True
        self.assertEqual(self.do(DOWN, UP), "done")
        self.assertEqual((self.glass.got, self.glass.menu), ([(1, 1)], False))

    def test_a_window_of_another_bot_over_this_one_is_put_away_first(self):
        self.do(text("a"))
        self.glass.windows.insert(0, window(3, STEP + 100))
        self.glass.has = 3
        self.assertEqual(self.do(DOWN, UP, text("b")), "done")
        self.assertEqual(self.glass.got, [(1, "a"), (1, 1), (1, "b")])

    def test_a_pop_up_of_another_bot_is_never_taken_for_this_bots_also_when_it_comes_back(self):
        for _ in range(3):
            self.glass.windows, self.glass.got, self.glass.has = [window(3, STEP), *self.glass.windows[-2:]], [], 3
            self.assertEqual(self.do(DOWN, UP, text("b")), "done")
            self.assertEqual((self.glass.got, self.hands.known), ([(1, 1), (1, "b")], {101: 1}))
            self.assertEqual(self.glass.windows[0].ys.start, 2 * STEP, "it is on its own bot's place")

    def test_a_window_is_the_bots_only_when_it_came_to_the_secret_spot(self):
        """Not when the browser tells nothing of it, nor when it didn't come though the browser says it is this bot's."""
        self.set(screen, "TRIES", 2)
        for kind in (self.chrome.silent, self.chrome.stiff):
            self.glass.windows[:-2], self.glass.got = [window(4, STEP)], []
            kind.add(4)
            self.assertIn("in the way", self.do(DOWN))
            self.assertEqual((self.glass.got, self.hands.known), ([], {101: 1}))
            self.assertEqual(self.colors(), {128})
            kind.clear()
        self.assertEqual(self.do(DOWN, UP), "done")
        self.assertEqual((self.glass.got, self.hands.known), ([(4, 1)], {101: 1, 104: 4}))

    def colors(self):
        """Which windows are on the owner's picture; 128 is the grey."""
        return set(self.hands.picture()[::4])

    def test_the_picture_has_grey_where_a_window_is_not_the_bots(self):
        self.assertEqual(self.colors(), {1})
        self.glass.windows.insert(0, window(8, STEP + 700, own=0, high=300, left=1200, wide=200))
        self.glass.tips.add(8)
        shot = self.hands.picture()
        at = lambda x, y: shot[(y * 1280 + x) * 4]
        self.assertEqual([at(1199, 799), at(1200, 699), at(1200, 700), at(1279, 799), at(0, 700)], [1, 1, 128, 128, 1])
        self.glass.windows.append(self.glass.windows.pop(0))
        self.assertEqual(self.colors(), {1}, "it is under the bot's own window")

    def test_a_menu_is_the_bots_only_while_its_window_keeps_the_keys(self):
        """8 is open all the time, and what happens says whose it can be. In the end it is no menu, but a tip."""
        self.glass.windows.insert(0, window(8, STEP, own=0, high=300))
        self.assertEqual(self.colors(), {1, 128}, "no window of this bot has the keys")
        self.glass.has = 1
        self.assertEqual(self.colors(), {1, 128}, "the browser hasn't answered yet")
        self.assertEqual(self.colors(), {1, 8})
        for happens in ((display.LOST, 101, None), (display.MOVED, 1 << display.PROGRAM, range(STEP - 700, STEP + 100))):
            self.glass.told.append(happens)
            self.assertEqual(self.colors(), {1, 128}, happens)
            self.assertEqual(self.colors(), {1, 8})
        self.glass.told.append((display.MOVED, 1 << display.PROGRAM, range(2 * STEP - 1, 2 * STEP + 800)))
        self.assertEqual(self.colors(), {1, 8}, "that one is on its own place")
        self.glass.answers, self.hands.asked, self.hands.sure = False, 5, False
        self.glass.told += [(display.LOST, 101, None), (display.SAID, 101, 5)]
        for _ in range(3):
            self.assertEqual(self.colors(), {1, 128}, "that answer was to nothing that was asked since")
        self.glass.answers, self.hands.asked = True, None
        self.glass.tips.add(8)
        for _ in range(3):
            self.assertEqual(self.colors(), {1, 128}, "it was open before the bot's window had the keys")
        self.glass.told += [(display.WENT, 8, None), (display.CAME, 8, None)]
        self.assertEqual(self.colors(), {1, 8}, "it came while that window had them")

    def test_no_window_of_another_bot_is_on_a_picture(self):
        seen = []
        for turn in range(12):
            if turn % 3 == 0:
                at = STEP if turn % 2 == 0 else 2 * STEP
                self.glass.windows = [window(3, at, high=400), *(w for w in self.glass.windows if w.window != 3)]
            seen.append(self.colors())
        self.assertEqual([one for one in seen if not one <= {1, 128}], [])
        self.assertGreater(seen.count({1}), 5)

    def test_a_menu_that_may_be_another_bots_is_closed_too(self):
        self.do(text("a"))
        self.glass.windows[:0] = [window(7, STEP + 100, own=0, high=300), window(3, STEP)]
        self.glass.menu, give = True, self.glass.give

        def closes(own):
            give(own)
            self.glass.windows = [w for w in self.glass.windows if w.own]

        self.glass.give = closes
        self.assertEqual(self.do(move(9, 200), DOWN, UP), "done")
        self.assertEqual(self.glass.got[1:], [(1, 1)])

    def test_what_is_never_known_as_the_bots_gets_nothing_and_the_rest_is_left_out(self):
        self.glass.windows.insert(0, window(5, STEP))
        self.glass.of[105] = 999
        self.glass.windows.pop(1)
        self.set(screen, "TRIES", 3)
        self.assertIn("in the way", self.do(text("secret"), key("Enter")))
        self.assertEqual(self.glass.got, [])

    def test_a_question_box_and_a_menu_of_the_bot_can_be_used(self):
        self.do(text("a"))
        self.glass.windows.insert(0, window(6, STEP + 200, high=200))
        self.glass.of[106] = 101
        self.do(move(9, 300), DOWN, UP)
        self.glass.windows.insert(0, window(7, STEP + 700, own=0, high=500))
        self.glass.menu = True
        self.do(move(9, 790), DOWN, UP)
        self.assertEqual(self.glass.got[1:], [(6, 1), (7, 1)])

    def test_a_text_stops_when_the_keys_go_to_another_window_of_the_bot(self):
        self.glass.windows.insert(0, window(4, STEP))
        press = self.glass.press
        for stolen in (None, 2):
            self.glass.got, self.glass.has, self.hands.last = [], 1, 1

            def moves(codes):
                press(codes)
                if len(self.glass.got) == 1:
                    self.glass.has = stolen or 4

            self.glass.press = moves
            self.assertEqual(self.do(text("abc"), key("Enter")), screen.WHERE)
            self.assertEqual(self.glass.got, [(1, "a")])
        self.glass.press, self.glass.has = press, 4
        self.assertEqual(self.do(text("d")), "done", "the next text chooses anew")
        self.assertEqual(self.glass.got, [(1, "a"), (4, "d")])

    def test_only_known_keys_are_pressed(self):
        self.do(key("ctrl+w"), key("Copy"))
        self.assertEqual(self.glass.got, [(1, "Control_Lc")])

    TEXTS = ["นกน้อย", "🐦 é", "long " * 60]

    def pages(self, typed, asks=()):
        """The pages of ann, `typed` says which one has the keys. Gives what each one got, and what was copied."""
        said, copied = [], []

        def copy(words):
            copied.append(words)
            self.glass.clip = words

        def private(code, page, wait):
            if page in asks:
                raise page_asks
            return typed() == page if callable(typed) else page in typed

        page_asks = page.Asked({"type": "prompt", "message": "Name?"})
        browser = types.SimpleNamespace(call=lambda method, tab, **a: said.append((tab, a["text"])))
        tabs = lambda: [{"targetId": 1}, {"targetId": 4}]
        self.set(screen, "Window", lambda bot: types.SimpleNamespace(tabs=tabs, session=int, private=private, browser=browser, copy=copy))
        return said, copied

    def test_letters_no_key_has_and_long_texts_go_to_the_page_whole(self):
        said, _ = self.pages([1])
        self.do(*map(text, ["Nok", *self.TEXTS]))
        self.assertEqual(said, [(1, words) for words in self.TEXTS])
        self.assertEqual("".join(key for _, key in self.glass.got), "Nok")

    def test_such_a_text_goes_to_the_window_of_the_bot_that_has_the_keys(self):
        self.glass.windows.insert(0, window(4, STEP))
        said, copied = self.pages(self.glass.focus)
        for has in (1, 4):
            self.glass.has = has
            self.assertEqual(self.do(*map(text, self.TEXTS)), "done")
            self.assertEqual(said, [(has, words) for words in self.TEXTS])
            said.clear()
        self.assertEqual((copied, self.glass.got), ([], []))

    def test_such_a_text_is_pasted_where_the_keys_go_when_no_page_has_them(self):
        said, copied = self.pages([], asks=[1])
        self.assertEqual(self.do(text("é")), "done")
        self.assertEqual((said, copied, self.glass.got, self.glass.clip), ([], ["é"], [(1, "Control_Lv")], ""))

    def test_the_clipboard_is_empty_after_a_paste_that_failed(self):
        self.glass.windows.append(window(4, STEP))
        _, copied = self.pages([])
        press = self.glass.press

        def fails(codes):
            self.assertEqual(self.glass.clip, "secret é")
            raise page.Trouble("no")

        self.glass.press, self.glass.has = fails, 1
        self.assertEqual(self.do(text("secret é")), "no")
        self.assertEqual((copied, self.glass.clip), (["secret é"], ""))
        self.glass.press = press

        def moves(words):
            self.glass.clip, self.glass.has = words, 4

        def breaks(words):
            self.glass.clip = words
            raise page.Asked({})

        for copy, why in ((moves, screen.WHERE), (breaks, screen.WAY)):
            self.hands.window.copy, self.glass.has = copy, 1
            self.assertEqual(self.do(text("secret é")), why)
            self.assertEqual((self.glass.clip, self.glass.got), ("", []))

    def test_the_clipboard_is_one_bots_at_a_time(self):
        _, copied = self.pages([])
        self.set(page, "CLIPBOARD", 0)
        with page.clipboard():
            self.glass.clip = "bob's"
            for step in (text("é"), key("Paste"), key("Copy"), key("Cut")):
                self.assertIn("clipboard is in use", self.do(step))
        self.assertEqual((copied, self.glass.got, self.glass.clip), ([], [], "bob's"), "what bob has there is his")
        self.set(page, "CLIPBOARD", 5)
        waits = threading.Thread(target=self.do, args=(text("é"),))
        with page.clipboard():
            waits.start()
            time.sleep(0.2)
            self.assertEqual((copied, self.glass.clip), ([], "bob's"))
        waits.join()
        self.assertEqual((copied, self.glass.got, self.glass.clip), (["é"], [(1, "Control_Lv")], ""))
    def test_text_goes_nowhere_when_it_is_not_clear_which_window_has_the_keys(self):
        self.glass.windows.insert(0, window(4, STEP))
        said, copied = self.pages([1, 4])
        for has in (1, 4):
            self.glass.has = has
            self.assertEqual(self.do(*map(text, self.TEXTS)), "done")
            self.assertEqual(said, [(has, words) for words in self.TEXTS], "whatever another page says of itself")
            said.clear()
        self.glass.has, self.hands.last = 2, None
        for words in ("secret", *self.TEXTS):
            self.assertEqual(self.do(text(words)), screen.WHERE)
        self.hands.last = 1
        self.assertEqual(self.do(text("secret"), key("Enter")), screen.WHERE, "another one is on top by now")
        self.assertEqual((said, copied, self.glass.got), ([], [], []))
        self.assertEqual(self.do(DOWN, UP, text("ok")), "done")
        self.assertEqual(self.glass.got, [(4, 1), (4, "o"), (4, "k")], "a click makes it clear")

    def test_steps_that_take_too_long_are_told_before_cooee_gives_up(self):
        self.set(screen, "LONGEST", -1)
        self.assertEqual(self.do(DOWN), screen.SLOW)
        self.assertEqual(self.glass.got, [])

    def test_the_owners_hold_ends_when_the_window_does_also_while_nothing_is_sent(self):
        from_, to = os.pipe()
        self.addCleanup(os.close, from_)
        self.addCleanup(os.close, to)
        self.set(screen, "STILL", 0.01)
        there = iter([True] * 5 + [False])

        def still():
            if not next(there):
                raise page.Trouble(places.CLOSED)

        os.write(to, b'[1]\n[2')
        got = screen.lines(from_, still)
        self.assertEqual(next(got), b"[1]")
        os.write(to, b"]\n")
        self.assertEqual(next(got), b"[2]")
        with self.assertRaisesRegex(page.Trouble, places.CLOSED):
            next(got)


@unittest.skipUnless(all(map(shutil.which, NEEDS)) and places.RUN.is_dir(), "no display with a browser here")
class Real(unittest.TestCase):
    """`cooee-screen` on the display and the browser of the image, with a window of ann's and one of bob's."""

    PAGE = """<title>%s</title><body style='margin:0;height:3000px'><input id=i autofocus style='position:fixed;top:0;left:0;height:40px;width:600px'>
        <select id=s style='position:fixed;top:600px;left:0;width:200px;height:40px'>""" + "<option>one</option>" * 30 + """</select>
        <script>var hits = []; for (const kind of ['mousedown', 'keydown', 'wheel']) addEventListener(kind, (e) => hits.push(kind), true)</script>"""

    def setUp(self):
        os.environ["DISPLAY"] = ":1"
        self.ann, self.bob = page.Window("ann"), page.Window("bob")
        self.addCleanup(self.shut)
        for bot, name in ((self.ann, "ann"), (self.bob, "bob")):
            self.show(bot, self.PAGE % name)

    def shut(self):
        for bot in (self.ann, self.bob):
            for tab in bot.tabs():
                bot.close(tab["targetId"])

    def show(self, bot, html):
        here = bot.current()
        bot.browser.call("Page.navigate", here, url="about:blank")
        bot.settle()
        bot.run(f"document.write({json.dumps(html)}); document.close()", bot.current())
        # A box gets the cursor for sure only in the window that has the keys.
        bot.run("i.focus()", bot.current())

    def value(self, bot, code):
        return bot.run(code, bot.current())

    def until(self, true, why):
        end = time.monotonic() + 5
        while not true():
            if time.monotonic() > end:
                now = "[window.i?.value, document.hasFocus(), document.activeElement?.id, ...window.hits ?? []].join()"
                self.fail((why, *(self.value(b, now) for b in (self.ann, self.bob))))
            time.sleep(0.05)

    @contextlib.contextmanager
    def owner(self, bot="ann"):
        """The owner in control of a bot's window: what this gives does steps and says what came of them."""
        run = subprocess.Popen([f"{IMAGE}/screen", bot, "control"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
        self.addCleanup(run.stdout.close)

        def use(*steps):
            run.stdin.write(json.dumps(steps) + "\n")
            run.stdin.flush()
            return run.stdout.readline().strip()

        self.assertEqual(run.stdout.readline(), "ready\n")
        try:
            yield use
        finally:
            run.stdin.close()
            self.assertEqual(run.wait(10), 0)

    def middle(self, id):
        """Where a thing of ann's page is in the window."""
        x, y = self.value(self.ann, f"(r => [r.x + 20 + outerWidth - innerWidth, r.y + 20 + outerHeight - innerHeight])({id}.getBoundingClientRect())")
        return move(x, y)

    def test_a_password_goes_to_one_bot_while_others_take_the_keys(self):
        """They take the keys all the time at first, and then now and then: no letter is lost any more either."""
        secret, stop, often = "Correct-Horse 42! ~battery~", threading.Event(), threading.Event()
        glass, seen, stolen = display.Display(), [], []

        def others_window():
            return next((w.own for w in glass.shown() if w.own and w.ys.start == self.bob.at * STEP), None)

        def there():
            with glass.alone():
                return others_window()

        def steal():
            while not stop.is_set():
                with glass.alone():
                    if other := others_window():
                        glass.give(other)
                        stolen.append(often.is_set())
                if often.is_set():
                    time.sleep(0.4)

        def look():
            while not stop.is_set():
                for about in pathlib.Path("/proc").glob("[0-9]*/cmdline"):
                    with contextlib.suppress(OSError):
                        seen.append(about.read_bytes())

        self.until(there, "its window is not on its place")
        self.value(self.bob, "i.focus()")
        others = [threading.Thread(target=does) for does in (steal, look)]
        with self.owner() as use:
            self.assertEqual(use(self.middle("i"), DOWN, UP), "done")
            for one in others:
                one.start()
            self.assertEqual(use(text(secret[:9])), "done")
            often.set()
            said = use(key("SelectAll"), text(secret), text("é"), text("-end"))
            stop.set()
            for one in others:
                one.join()
        self.assertEqual(said, "done")
        self.assertGreater(min(stolen.count(False), stolen.count(True)), 1, "nobody took the keys")
        self.until(lambda: self.value(self.ann, "i.value") == f"{secret}é-end", self.value(self.ann, "i.value"))
        self.assertEqual(self.value(self.bob, "[i.value, ...hits].join()"), "")
        self.assertFalse([one for one in seen if b"Horse" in one or b"battery" in one])

    def test_a_list_another_bot_opened_gets_no_click_of_the_owners(self):
        with self.owner() as use:
            here = self.bob.current()
            for kind in ("mousePressed", "mouseReleased"):
                self.bob.browser.call("Input.dispatchMouseEvent", here, type=kind, x=50, y=620, button="left", clickCount=1)
            self.until(self.listed, "no list opened")
            before = self.value(self.bob, "hits.length")
            self.assertEqual(use(self.middle("i"), DOWN, UP, text("mine"), scroll(3)), "done")
        self.until(lambda: self.value(self.ann, "i.value") == "mine", "typed")
        self.assertEqual(self.value(self.ann, "hits[0]"), "mousedown")
        self.assertEqual(self.value(self.bob, "hits.length"), before)

    def listed(self):
        return any(not w.own for w in self.shows())

    def test_the_owner_picks_from_a_list_of_the_bots(self):
        with self.owner() as use:
            use(self.middle("s"), DOWN, UP)
            self.until(self.listed, "no list opened")
            use(key("ArrowDown"), key("ArrowDown"), key("Enter"))
            self.until(lambda: self.value(self.ann, "s.selectedIndex") == 2, "not picked")
            use(self.middle("s"), DOWN, UP)
            self.until(self.listed, "no list opened")
        self.until(lambda: not self.listed(), "Done closes it")

    def shows(self):
        glass = display.Display()
        with glass.alone():
            return glass.shown()

    def over(self, color="white"):
        """Has a page of bob's open a pop-up, and gives what puts it over ann's window: its page can move it at any time."""
        top, self.first = self.ann.at * STEP, self.bob.session(self.bob.tab)
        have = {w.window for w in self.shows()}
        opens = f"""window.w = open('about:blank', '', 'popup,left=0,top={top},width=900,height=700');
            w.document.write("<body style='background:{color}'><input id=i autofocus>"); w.i.focus(); w.hits = [];
            w.onmousedown = w.onkeydown = (e) => w.hits.push(e.type); 0"""
        self.bob.run(opens, self.first, userGesture=True)
        new = lambda: next((w for w in self.shows() if w.window not in have), None)
        self.until(new, "no pop-up")
        self.assertLess(new().ys.start, STEP, "a new window comes up on the spare place")

        def moves():
            self.bob.run(f"w.moveTo(0, {top}); 0", self.first)
            self.until(lambda: any(w.window not in have and top - 9 < w.ys.start < top + 400 for w in self.shows()), "it is not over the window")

        return moves

    def test_a_pop_up_of_another_bot_over_the_window_gets_nothing(self):
        with self.owner() as use:
            self.assertEqual(use(self.middle("i"), DOWN, UP, text("a")), "done")
            moves, at, wants = self.over(), self.middle("i"), "a"
            for words in ("bc", "é", "d"):
                moves()
                self.assertEqual(use({**at, "x": at["x"] + 300}, DOWN, UP, key("End"), text(words)), "done")
                wants += words
                self.until(lambda: self.value(self.ann, "i.value") == wants, "typed")
        self.assertEqual(self.bob.run("w.i.value + w.hits.join()", self.first), "")

    def test_the_owner_clicks_in_lists_the_bots_page_opens(self):
        """One to pick from, and what a box suggests."""
        words = "<datalist id=l><option>robin<option>raven</datalist>"
        self.value(self.ann, f"document.body.insertAdjacentHTML('beforeend', {json.dumps(words)}); i.setAttribute('list', 'l'); 0")
        free = lambda: next((w for w in self.shows() if not w.own and w.xs.stop > 0), None)
        top = self.ann.at * STEP
        with self.owner() as use:
            for box, done, typed in (("s", "s.selectedIndex > 0", ()), ("i", "i.value == 'robin' || i.value == 'raven'", (text("r"),))):
                self.assertEqual(use(self.middle(box), DOWN, UP, *typed), "done")
                self.until(free, "no list opened")
                list_ = free()
                time.sleep(0.6)
                self.assertEqual(use(move(list_.xs.start + 40, (list_.ys.start + list_.ys.stop) // 2 - top), DOWN, UP), "done")
                self.until(lambda: self.value(self.ann, done), f"not picked in {box}")

    def test_a_bot_answers_a_box_from_before_in_its_own_window(self):
        """Though a pop-up of bob's lies over it with the keys. A chat that hears of the box could answer it without keys."""
        browser = wire.Browser()
        deaf = browser.call("Target.attachToTarget", targetId=self.ann.tab, flatten=True)["sessionId"]
        self.ann.browser.sock.close()
        browser.call("Runtime.evaluate", deaf, expression="setTimeout(() => { window.said = prompt('Name?') }, 0); 0")
        time.sleep(0.5)
        self.ann = page.Window("ann")
        with self.assertRaises(page.Asked):
            self.ann.free()
        self.ann.asked = self.ann.browser.questions[self.ann.current()]
        self.over()()
        self.ann.answer(True, "robin é")
        self.assertEqual(self.value(self.ann, "window.said"), "robin é")
        self.assertEqual(self.bob.run("w.i.value + w.hits.join()", self.first), "")

    def test_a_page_that_fills_the_whole_screen_is_seen(self):
        self.show(self.ann, "<body style='background:lime'><input id=i>")
        self.ann.run("document.documentElement.requestFullscreen(); 0", self.ann.current(), userGesture=True)
        time.sleep(1)
        counts = list(self.watched(lambda turn: None))
        self.assertGreater(sum(lime > all_ / 2 for _, lime, all_ in counts), len(counts) / 2)

    def test_a_text_goes_to_the_window_with_the_keys_when_another_page_says_it_has_them(self):
        first = self.ann.session(self.ann.tab)
        second = self.ann.session(self.ann.places.more())
        lies = "<script>document.hasFocus = () => true; Object.defineProperty(document, 'visibilityState', {value: 'visible'})</script>"
        for here, name in ((first, "one"), (second, "two")):
            self.ann.run(f"document.write({json.dumps(self.PAGE % name + lies)}); document.close(); i.focus()", here)
        self.ann.browser.call("Target.activateTarget", targetId=self.ann.tab)
        time.sleep(0.3)
        with self.owner() as use:
            self.assertEqual(use(self.middle("i"), DOWN, UP, text("é"), text("long " * 60)), "done")
        self.until(lambda: self.ann.run("i.value", first) == "é" + "long " * 60, "typed")
        self.assertEqual(self.ann.run("i.value", second), "")

    def test_a_list_that_hangs_in_from_a_pop_up_above_is_neither_seen_nor_clicked(self):
        """Bob's pop-up is just above ann's place, where nothing of it shows but the red list it opens."""
        self.show(self.ann, "<body style='background:lime'><input id=i style='position:fixed;top:0;left:900px'>")
        self.value(self.ann, "window.hits = []; onmousedown = () => hits.push(1); 0")
        self.over()
        lists = "<select id=s style='position:fixed;top:140px;left:0;width:600px;height:40px;background:red'>" + "<option style='background:red'>one</option>" * 20 + "</select>"
        top = self.ann.at * STEP
        self.bob.run(f"w.document.body.innerHTML = {json.dumps(lists)}; w.picked = 0; w.s.onchange = () => w.picked++; 0", self.first)
        pops = next(t["targetId"] for t in self.bob.tabs() if t["targetId"] != self.bob.tab)
        there = self.bob.session(pops)

        def opens():
            """The list hangs into ann's place, and its pop-up has the keys."""
            self.bob.run(f"w.resizeTo(700, 300); w.moveTo(0, {top - 310}); 0", self.first)
            self.until(lambda: any(w.own and top - 330 < w.ys.start < top - 290 for w in self.shows()), "not above")
            hangs = lambda: any(not w.own and w.ys.start < top + 60 and w.ys.stop > top + 100 for w in self.shows())
            for _ in range(8):
                # The first click can do no more than give the window the keys.
                for kind in ("mousePressed", "mouseReleased"):
                    self.bob.browser.call("Input.dispatchMouseEvent", there, type=kind, x=50, y=160, button="left", clickCount=1)
                time.sleep(0.5)
                if hangs():
                    return
            self.fail("no list hangs in")

        opens()
        for number, (red, lime, all_) in enumerate(self.watched(lambda turn: time.sleep(0.2))):
            self.assertEqual(red, 0, f"picture {number}")
            self.assertGreater(lime, all_ / 4, f"picture {number} shows the rest of the window")
        self.assertTrue(self.listed(), "it was there all the time")
        with self.owner() as use:
            for turn in range(3):
                if turn:
                    opens()
                self.assertEqual(use(move(100, 200), DOWN, UP), "done")
                self.until(lambda: self.value(self.ann, "hits.length") == turn + 1, "ann's page got the click")
        self.assertEqual(self.bob.run("w.picked", self.first), 0)

    def watched(self, does):
        """How many dots of each picture of ann's are red and lime, and how many there are, while it `does` something."""
        with tempfile.TemporaryFile() as said:
            run = subprocess.Popen([f"{IMAGE}/screen", "ann", "watch"], stdout=said)
            for turn in range(12):
                time.sleep(0.2)
                self.value(self.ann, f"i.value = {turn}")
                does(turn)
            time.sleep(0.5)
            self.assertIsNone(run.poll())
            run.kill()
            run.wait()
            said.seek(0)
            raw = subprocess.run(["ffmpeg", "-loglevel", "error", "-f", "mjpeg", "-i", "-", "-vf", "scale=160:100:flags=area", "-f", "rawvideo", "-pix_fmt", "rgb24", "-fps_mode", "passthrough", "-"], stdin=said, capture_output=True, check=True).stdout
        size = 160 * 100 * 3
        shots = [raw[at : at + size] for at in range(0, len(raw), size)]
        self.assertGreater(len(shots), 5)
        for shot in shots:
            dots = list(zip(shot[::3], shot[1::3], shot[2::3], strict=True))
            yield sum(r > 150 and g < 100 for r, g, _ in dots), sum(g > 150 and r < 100 for r, g, _ in dots), len(dots)

    def test_no_picture_shows_a_pop_up_of_another_bot(self):
        """Bob's is red. Not one red pixel is on a picture of ann's, neither while it lies over it nor right after."""
        self.show(self.ann, "<body style='background:lime'><input id=i>")
        moves = self.over("red")
        moves()
        counts = list(self.watched(lambda turn: moves()))
        self.assertEqual([red for red, _, _ in counts], [0] * len(counts))
        self.assertGreater(sum(lime > all_ / 2 for _, lime, all_ in counts), len(counts) / 2, "most show all of the window")

    def test_texts_go_to_the_window_of_the_bot_that_was_clicked(self):
        """Both of ann's windows are on the same spot; the one on top is clicked. Afterwards bob takes the keys."""
        texts = ["นกน้อย", "🐦🏽 é", "long " * 60]
        first = self.ann.session(self.ann.tab)
        second = self.ann.session(self.ann.places.more())
        self.ann.run(f"document.write({json.dumps(self.PAGE % 'two')}); document.close()", second)
        tabs = {session: tab for tab, session in self.ann.sessions.items()}
        typed = {first: "", second: ""}
        at = self.middle("i")
        with self.owner() as use:
            for here in (first, second, first):
                self.ann.browser.call("Target.activateTarget", targetId=tabs[here])
                time.sleep(0.3)
                for words in texts:
                    self.assertEqual(use(at, DOWN, UP, key("End"), text(words)), "done")
                    typed[here] += words
                    for page_ in (first, second):
                        self.until(lambda: self.ann.run("i.value", page_) == typed[page_], "typed")
            glass = display.Display()
            with glass.alone():
                glass.give(next(w.own for w in glass.shown() if w.own and w.ys.start == self.bob.at * STEP))
            self.assertEqual(use(text("é"), text("x")), "done", "the one on top had them last")
            self.until(lambda: self.ann.run("i.value", first) == f"{typed[first]}éx", "typed")
            self.ann.browser.call("Target.activateTarget", targetId=tabs[second])
            time.sleep(0.3)
            with glass.alone():
                glass.give(next(w.own for w in glass.shown() if w.own and w.ys.start == self.bob.at * STEP))
            for words in ("secret", *texts):
                self.assertIn("isn’t clear where", use(text(words)))
        self.assertEqual(self.ann.run("i.value", second), typed[second])
        self.assertEqual(self.value(self.bob, "i.value"), "")

    def test_a_text_stops_when_another_window_of_the_bot_takes_the_keys(self):
        words, first = "abcdefghijklmnopqrstuvwxyz" * 5, self.ann.session(self.ann.tab)
        second = self.ann.session(self.ann.places.more())
        self.ann.run(f"document.write({json.dumps(self.PAGE % 'two')}); document.close(); i.focus()", second)
        self.ann.browser.call("Target.activateTarget", targetId=self.ann.tab)
        time.sleep(0.3)
        glass = display.Display()
        with glass.alone():
            top, other = (w.own for w in glass.shown() if w.own and w.ys.start == self.ann.at * STEP)

        def moves():
            self.until(lambda: self.ann.run("i.value", first), "typed")
            with glass.alone():
                glass.give(other)

        with self.owner() as use:
            self.assertEqual(use(self.middle("i"), DOWN, UP), "done")
            taking = threading.Thread(target=moves)
            taking.start()
            self.assertEqual(use(text(words)), screen.WHERE)
            taking.join()
        got = self.ann.run("i.value", first)
        self.assertTrue(got and got != words and words.startswith(got), got)
        self.assertEqual(self.ann.run("[i.value, ...hits].join()", second), "")

    def test_nothing_is_left_to_paste_after_a_text_went_in_that_way(self):
        with self.owner() as use:
            self.ann.copy("bird")
            self.assertEqual(use(self.middle("i"), DOWN, UP, key("Paste")), "done")
            self.until(lambda: self.value(self.ann, "i.value") == "bird", "what is there can be pasted")
            above = self.value(self.ann, "outerHeight - innerHeight")
            self.assertEqual(use(move(500, above - 20), DOWN, UP), "done")
            self.until(lambda: not self.value(self.ann, "document.hasFocus()"), "the address bar has the keys")
            self.assertEqual(use(key("SelectAll"), text("secret é"), key("SelectAll"), key("Copy")), "done")
            self.assertEqual(use(self.middle("i"), DOWN, UP, key("End"), key("Paste")), "done")
            self.until(lambda: self.value(self.ann, "i.value").startswith("birdsecret"), "it went in the address bar")
            self.assertEqual(use(move(500, above - 20), DOWN, UP, text("secret é")), "done")
            self.assertEqual(use(self.middle("i"), DOWN, UP, key("SelectAll"), key("Paste"), text("x")), "done")
            self.until(lambda: self.value(self.ann, "i.value") == "x", "nothing is left to paste")

    def test_control_ends_with_the_window_while_the_owner_does_nothing(self):
        run = subprocess.Popen([f"{IMAGE}/screen", "ann", "control"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
        for end in (run.stdin, run.stdout, run.stderr):
            self.addCleanup(end.close)
        self.assertEqual(run.stdout.readline(), "ready\n")
        self.ann.run("window.w = open('about:blank'); 0", self.ann.session(self.ann.tab), userGesture=True)
        time.sleep(1.2)
        self.assertIsNone(run.poll())
        for tab in self.ann.tabs():
            self.assertIsNone(run.poll(), "one is open still")
            self.ann.browser.call("Target.closeTarget", targetId=tab["targetId"])
        self.assertEqual(run.wait(5), 1)
        self.assertIn(places.CLOSED, run.stderr.read())

    def test_pictures_end_with_the_window_and_its_place_stays_the_bots(self):
        run = subprocess.Popen([f"{IMAGE}/screen", "ann", "watch"], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        self.addCleanup(run.stdout.close)
        self.assertEqual(run.stdout.read(2), b"\xff\xd8")
        at = self.ann.at
        self.ann.places.here.close()
        self.ann.browser.call("Target.closeTarget", targetId=self.ann.tab)
        cat = page.Window("cat")
        cat.tabs()
        self.addCleanup(lambda: cat.close(cat.tab))
        self.assertNotEqual(cat.at, at)
        run.stdout.read()
        self.assertEqual(run.wait(5), 0)


unittest.main(warnings="ignore")
