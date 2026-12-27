"""Tests the browser tools without a browser. `browser_test.py <image folder>`; place/tests.rs runs it."""

import contextlib
import importlib.machinery
import importlib.util
import json
import pathlib
import re
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time
import unittest

IMAGE = sys.argv.pop(1)
sys.path.insert(0, IMAGE)
import display
import page
import places
import wire


class FakeBrowser(threading.Thread):
    """Answers like the browser does; `play` gets each message and a way to send bytes."""

    def __init__(self, play):
        super().__init__(daemon=True)
        self.play, self.talks = play, []
        self.door = socket.create_server(("127.0.0.1", 0))
        self.port = self.door.getsockname()[1]
        self.start()

    def run(self):
        while True:
            self.meet()

    def meet(self):
        first, _ = self.door.accept()
        first.recv(4096)
        about = json.dumps({"webSocketDebuggerUrl": f"ws://127.0.0.1:{self.port}/devtools/browser/one"})
        first.sendall(f"HTTP/1.1 200 OK\r\nContent-Length: {len(about)}\r\n\r\n{about}".encode())
        talk, _ = self.door.accept()
        self.talks.append(talk)
        threading.Thread(target=self.talk, args=(talk, talk.makefile("rb")), daemon=True).start()

    def die(self):
        """Ends every connection, as a browser that is killed does; the next one finds it started again."""
        for talk in self.talks:
            talk.shutdown(socket.SHUT_RDWR)
        self.talks.clear()

    def next(self, lines):
        try:
            return lines.read(2)
        except OSError:
            return b""

    def talk(self, talk, lines):
        while lines.readline().strip():
            pass
        talk.sendall(b"HTTP/1.1 101 Switching Protocols\r\n\r\n")
        while head := self.next(lines):
            size = head[1] & 127
            if size > 125:
                size = int.from_bytes(lines.read(2 if size == 126 else 8), "big")
            mask = lines.read(4)
            text = bytes(b ^ mask[i % 4] for i, b in enumerate(lines.read(size)))
            self.play(json.loads(text), talk.sendall)


def frame(message, first=0x81):
    text = message if isinstance(message, bytes) else json.dumps(message).encode()
    size = len(text)
    head = struct.pack("!BB", first, size) if size < 126 else struct.pack("!BBQ", first, 127, size)
    return head + text


class Wire(unittest.TestCase):
    def test_long_and_split_messages_arrive_whole(self):
        def play(asked, send):
            text = json.dumps({"id": asked["id"], "result": {"said": asked["params"]["text"]}}).encode()
            send(frame(text[:9], 0x01) + frame(b"", 0x89) + frame(text[9:], 0x80))

        browser = wire.Browser(FakeBrowser(play).port)
        for size in (5, 300, 70000):
            self.assertEqual(browser.call("Echo", text="ฉ" * size)["said"], "ฉ" * size)

    def test_a_slow_answer_does_not_break_the_next_one(self):
        half = {}

        def play(asked, send):
            whole = frame({"id": asked["id"], "result": {"to": asked["method"]}})
            if asked["method"] == "Slow":
                half["rest"] = whole[7:]
                send(whole[:7])
            else:
                send(half["rest"] + whole)

        browser = wire.Browser(FakeBrowser(play).port)
        with self.assertRaises(wire.Trouble):
            browser.call("Slow", wait=0.2)
        self.assertEqual(browser.call("Next")["to"], "Next")

    def test_a_question_from_the_page_ends_the_wait(self):
        def play(asked, send):
            send(frame({"method": "Page.javascriptDialogOpening", "sessionId": "s", "params": {"type": "alert", "message": "Sure?"}}))

        browser = wire.Browser(FakeBrowser(play).port)
        for _ in range(2):
            with self.assertRaisesRegex(wire.Asked, "Sure"):
                browser.call("Click", "s")
        self.assertEqual(browser.count, 1, "a page that asks is not called again")


class Pages:
    """What the browser has open: `tabs` by name, with their window and opener, the `box` each one shows, and the `stuck` ones."""

    def __init__(self):
        self.lefts, self.tabs, self.tops, self.box, self.hears, self.waiting = {}, {}, {}, {}, {}, []
        self.count, self.picture, self.copied = 0, {"data": "photo"}, []
        self.stuck, self.typed, self.pressed, self.opened = set(), [], [], []
        self.mouse, self.held, self.moving, self.middle = [], None, 0, [5, 5]
        self.looks, self.still, self.typing, self.took = {}, [], [], []
        self.hidden = set()
        self.says = {"Sets": {"set": False}, "Scrolls": {"moved": 0}, "Picks": {"done": True}}

    def add(self, opener=None):
        self.count += 1
        name = f"tab{self.count}"
        self.tabs[name] = {"windowId": self.count, "openerId": opener}
        self.tops[self.count] = 0
        return name

    def ask(self, tab, message):
        self.box[tab] = message
        for session, send in self.hears.items():
            if session.split("/")[0] == tab:
                asked = {"type": "prompt", "message": message, "defaultPrompt": "Bob"}
                send(frame({"method": "Page.javascriptDialogOpening", "sessionId": session, "params": asked}))

    def close_box(self, tab):
        del self.box[tab]
        self.answer_late()

    def answer_late(self):
        for send, id in self.waiting:
            send(frame({"id": id, "result": {}}))

    def play(self, asked, send):
        method, a, session = asked["method"], asked["params"], asked.get("sessionId", "")
        tab = session.split("/")[0]
        if method == "Page.enable":
            self.hears[session] = send
        held = {tab, *(t for t, had in self.tabs.items() if had["openerId"] == tab)}
        if tab in self.stuck or tab and held & set(self.box) and method != "Page.handleJavaScriptDialog":
            self.waiting.append((send, asked["id"]))
            return
        if self.moving > 0 and method == "Runtime.evaluate":
            self.moving -= 1
            send(frame({"id": asked["id"], "error": {"message": "Cannot find context with specified id"}}))
            return
        got = getattr(self, method.split(".")[1], lambda tab, a: {})(tab, a)
        if tab not in self.box:
            send(frame({"id": asked["id"], **({"result": got} if got is not None else {"error": {"message": "no"}})}))

    def getTargets(self, tab, a):
        return {"targetInfos": [{"targetId": t, "type": "page", "title": t, "url": "", **had} for t, had in self.tabs.items()]}

    def createTarget(self, tab, a):
        return {"targetId": self.add()}

    def closeTarget(self, tab, a):
        del self.tabs[a["targetId"]]
        for had in self.tabs.values():
            if had["openerId"] == a["targetId"]:
                had["openerId"] = None
        return {}

    def getWindowForTarget(self, tab, a):
        return {"windowId": self.tabs[a["targetId"]]["windowId"]}

    def setWindowBounds(self, tab, a):
        self.tops[a["windowId"]], self.lefts[a["windowId"]] = a["bounds"]["top"], a["bounds"]["left"]
        return {}

    def getWindowBounds(self, tab, a):
        return {"bounds": {"top": self.tops[a["windowId"]], "height": 800}}

    def attachToTarget(self, tab, a):
        self.count += 1
        return {"sessionId": f"{a['targetId']}/{self.count}"}

    def navigate(self, tab, a):
        self.opened.append(a["url"])
        if "asks" in a["url"]:
            self.ask(tab, "Leave?")
        return {}

    def captureScreenshot(self, tab, a):
        if self.picture == "asks":
            self.ask(tab, "Late?")
        return self.picture

    def dispatchKeyEvent(self, tab, a):
        self.typed += a.get("commands", [])
        self.pressed.append(a.get("key"))
        return {}

    def dispatchMouseEvent(self, tab, a):
        self.mouse.append(a["type"])
        return {}

    def moves_on(self, done, a, moving):
        """Goes on to another page as soon as the click is done."""
        self.moving = moving if a["type"] == "mouseReleased" else 0
        return done

    def insertText(self, tab, a):
        self.typed.append(a["text"])
        return {}

    def handleJavaScriptDialog(self, tab, a):
        self.typed.append(a["promptText"])
        self.close_box(tab)
        return {}

    def getFrameTree(self, tab, a):
        return {"frameTree": {"frame": {"id": "f"}}}

    def createIsolatedWorld(self, tab, a):
        return {"executionContextId": 1}

    def evaluate(self, tab, a):
        code = a["expression"]
        if code == "globalThis.cooee?.look":
            return {"result": {"value": self.looks.get(tab)}}
        if "cooee.still(" in code or "=== cooee.aim" in code:
            return {"result": {"value": self.still.pop(0) if self.still else True}}
        if "cooee.into ===" in code:
            return {"result": {"value": self.typing.pop(0) if self.typing else True}}
        if "cooee?.took" in code:
            return {"result": {"value": self.took.pop(0) if self.took else True}}
        if code.startswith("(// Says what is on a page"):
            self.looks[tab] = json.loads(f"[{code.rsplit(')(', 1)[1][:-1]}]")[2]
        page = {"title": tab, "url": "", "y": 0, "view": 1, "high": 1, "text": "words", "left": 0}
        if "cooee.middle(" in code or "cooee.enter(" in code:
            return {"result": {"value": self.middle}}
        if "cooee.whole" in a["expression"]:
            return {"result": {"value": self.held}}
        if "execCommand('copy')" in a["expression"]:
            self.copied.append(json.loads(a["expression"].rsplit("})(", 1)[1][:-1]))
            return {"result": {"value": True}}
        for start, said in self.says.items():
            if a["expression"].startswith(f"(// {start} "):
                return {"result": {"value": said}}
        known = {"document.visibilityState": "hidden" if tab in self.hidden else "visible", "document.readyState": "complete"}
        return {"result": {"value": known.get(a["expression"], page)}}


class Glass:
    """The display as the windows of `Pages` are on it: number 7 there is 107 to the display, in frame 207."""

    def __init__(self, chats):
        self.chats, self.has = chats, 0

    def shown(self):
        tops, lefts = self.chats.pages.tops, self.chats.pages.lefts
        there = {tab["windowId"] for tab in self.chats.pages.tabs.values()}
        return [display.Shown(n + 200, n + 100, range(lefts.get(n, 0), lefts.get(n, 0) + 1280), range(tops[n], tops[n] + 800)) for n in there]

    def spot(self, own):
        return next((w.xs.start, w.ys.start) for w in self.shown() if w.own == own)

    def give(self, own):
        self.has = own + 100

    def press(self, codes):
        self.chats.presses(self.has - 200, " ".join(codes))

    def forget(self):
        self.chats.emptied += 1

    alone = contextlib.nullcontext
    focus = lambda self: self.has
    grabbed = close = lambda self: None
    parent = lambda self, own: 0
    key = lambda self, name: name


class Chats(unittest.TestCase):
    """Whole tool calls, by chats of several bots, against `Pages`."""

    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        page.RUN = places.RUN = pathlib.Path(folder.name)
        page.STUCK, wire.WAIT = 0.3, 1
        page.on_display, page.PASTE = self.on_display, 0
        self.emptied = 0
        page.Display = lambda: Glass(self)
        self.pages, self.keys, self.pressed_in = Pages(), [], set()
        self.pages.add()
        self.browser = FakeBrowser(self.pages.play)
        page.Browser = lambda: wire.Browser(self.browser.port)
        loader = importlib.machinery.SourceFileLoader("tools", f"{IMAGE}/browser")
        self.tools = importlib.util.module_from_spec(importlib.util.spec_from_loader("tools", loader))
        loader.exec_module(self.tools)

    def presses(self, window, keys):
        self.keys.append(keys)
        self.pressed_in.add(window)
        if keys in ("Return", "Escape"):
            self.pages.close_box(next(iter(self.pages.box)))

    def on_display(self, *does):
        return {"ffmpeg": b"box"}.get(does[0], b"")

    def chat(self, bot):
        desk = self.tools.Desk(bot)

        def use(name, **a):
            start = time.monotonic()
            got = desk.answer("tools/call", {"name": f"browser_{name}", "arguments": a})
            self.assertLess(time.monotonic() - start, 5, "no waiting for a page that asks")
            pictures = [c["data"] for c in got["content"][1:]]
            return got["content"][0]["text"], pictures, got.get("isError", False)

        return use

    def tops(self, title):
        return self.pages.tops[self.pages.tabs[title]["windowId"]]

    def test_a_question_box_is_told_with_its_picture_and_can_be_answered(self):
        chat = self.chat("ann")
        for tool, a in (("open", {"address": "asks.example"}), ("look", {}), ("scroll", {})):
            said, pictures, bad = chat(tool, **a)
            self.assertIn('"Leave?".', said)
            self.assertIn("Use browser_answer", said)
            self.assertEqual((pictures, bad), (["Ym94"], False))
        self.assertIn("words", chat("answer", yes=True)[0])
        self.assertEqual(chat("look")[1], ["photo"])
        self.assertTrue(chat("answer", yes=True)[2], "nothing to answer")

    def test_a_picture_that_fails_never_takes_the_words_along(self):
        chat = self.chat("ann")
        self.pages.picture = None
        said, pictures, bad = chat("look")
        self.assertIn("words", said)
        self.assertEqual((pictures, bad), ([], False))
        self.pages.picture = "asks"
        self.assertIn("Late?", chat("look")[0])

    def test_a_later_chat_is_told_of_an_open_box_and_answers_it_with_keys(self):
        self.chat("ann")("look")
        self.pages.ask("tab2", "Sure?")
        for yes, text, keys in ((True, "ฉ", ["Control_L a", "Control_L v", "Return"]), (False, "x", ["Escape"])):
            chat, self.keys = self.chat("ann"), []
            said, pictures, _ = chat("scroll")
            self.assertIn("If the picture shows a question box", said)
            self.assertEqual(pictures, ["Ym94"])
            self.assertIn("words", chat("answer", yes=yes, text=text)[0])
            self.assertEqual((self.keys, self.pages.copied, self.emptied), (keys, ["ฉ"], 1))
            self.pages.box["tab2"] = "Again?"
        page.CLIPBOARD, said = 0, self.chat("ann")
        said("scroll")
        with page.clipboard():
            self.assertIn("the clipboard is in use", said("answer", yes=True, text="x")[0])
        self.assertEqual((self.pages.copied, self.emptied), (["ฉ"], 1))

    def test_a_new_tab_that_asks_at_once_holds_up_no_call(self):
        chat = self.chat("ann")
        chat("look")
        self.pages.box[self.pages.add("tab2")] = "Hello?"
        for _ in range(2):
            self.assertIn("If the picture shows a question box", chat("scroll")[0])
        self.assertIn("words", chat("answer", yes=True)[0])
        self.assertEqual(self.keys, ["Return"])

    def test_the_keys_that_answer_a_box_go_to_no_other_bots_window(self):
        for bot in ("ann", "bob"):
            self.chat(bot)("look")
        anns, bobs = (self.pages.tabs[tab]["windowId"] for tab in ("tab2", "tab4") if tab in self.pages.tabs)
        self.pages.ask("tab2", "Sure?")
        chat = self.chat("ann")
        chat("scroll")
        self.pages.tops[bobs] = self.pages.tops[anns]
        self.assertIn("words", chat("answer", yes=True, text="mine")[0])
        self.assertEqual((self.keys, self.pressed_in), (["Control_L a", "Control_L v", "Return"], {anns}))

    def test_a_page_that_never_answers_can_be_left(self):
        chat = self.chat("ann")
        chat("look")
        self.pages.stuck.add("tab2")
        for tool in ("scroll", "look", "back"):
            said, pictures, bad = chat(tool)
            self.assertIn("browser_open and browser_tab still work", said)
            self.assertEqual((pictures, bad), (["Ym94"], False))
        said, _, bad = chat("tab", do="new")
        fresh = list(self.pages.tabs)[-1]
        self.assertIn(f"Tabs: 1. tab2 (no answer) | 2. {fresh}", said)
        self.assertEqual((bad, self.tops(fresh)), (False, places.STEP))
        self.assertIn("words", chat("scroll")[0])
        self.assertIn("still work", chat("tab", do="show", tab=1)[0])
        self.assertIn("words", chat("tab", do="show", tab=2)[0])
        self.assertIn("words", chat("tab", do="close", tab=1)[0])
        self.assertNotIn("tab2", self.pages.tabs)

    def test_a_later_chat_leaves_a_page_that_never_answers_too(self):
        for tool, a in (("open", {"address": "b.example"}), ("tab", {"do": "close", "tab": 1}), ("tab", {"do": "new"})):
            self.chat("ann")("look")
            stuck = list(self.pages.tabs)[-1]
            self.pages.stuck.add(stuck)
            chat = self.chat("ann")
            self.assertIn("still work", chat("look")[0])
            said, _, bad = chat(tool, **a)
            self.assertIn("words", said)
            self.assertFalse(bad)
            self.assertEqual(stuck in self.pages.tabs, a.get("do") == "new")
            self.assertEqual(self.tops(list(self.pages.tabs)[-1]), places.STEP)

    def test_the_number_of_a_tab_holds_only_when_it_was_told(self):
        self.chat("ann")("look")
        chat = self.chat("ann")
        for do in ("show", "close"):
            self.assertEqual(chat("tab", do=do, tab=1), ("you haven't seen the tabs yet: look first", [], True))
        chat("look")
        for place in (0, 2, -1):
            self.assertEqual(chat("tab", do="close", tab=place), ("there is no such tab", [], True))
        self.assertIn("tab2", self.pages.tabs)
        self.assertFalse(chat("tab", do="close", tab=1)[2])
        self.assertNotIn("tab2", self.pages.tabs)

    def test_an_answer_is_only_for_the_question_that_was_told(self):
        chat = self.chat("ann")
        chat("look")
        first, second = "tab2", self.pages.add("tab2")
        self.assertIn(second, chat("look")[0])
        self.pages.ask(second, "Leave?")
        self.assertIn('"Leave?"', chat("scroll")[0])
        self.pages.box.clear()
        self.pages.closeTarget("", {"targetId": second})
        self.pages.ask(first, "Delete all?")
        said, _, bad = chat("answer", yes=True)
        self.assertTrue(not bad and '"Delete all?"' in said, said)
        self.assertEqual((self.pages.typed, list(self.pages.box)), ([], [first]))
        self.assertIn("words", chat("answer", yes=False)[0])
        self.assertEqual(self.pages.box, {})

    def test_a_page_that_was_only_busy_goes_on(self):
        chat = self.chat("ann")
        chat("look")
        self.pages.stuck.add("tab2")
        self.assertIn("still work", chat("look")[0])
        self.pages.stuck.clear()
        self.pages.answer_late()
        self.assertIn("words", chat("look")[0])

    def test_a_prompt_keeps_what_is_filled_in_unless_the_bot_says_more(self):
        chat = self.chat("ann")
        for a, filled in (({}, "Bob"), ({"text": ""}, ""), ({"text": "Zed"}, "Zed")):
            self.assertIn('"Leave?". The answer "Bob" is filled in.', chat("open", address="asks.example")[0])
            chat("answer", yes=True, **a)
            self.assertEqual(self.pages.typed.pop(), filled)

    def test_typing_goes_over_what_is_in_the_box_wherever_it_is(self):
        chat = self.chat("ann")
        chat("look")
        chat("type", text="new")
        chat("type", text="more", replace=False)
        self.assertEqual(self.pages.typed, ["selectAll", "new", "more"])

    def test_an_address_without_a_scheme_gets_one(self):
        chat = self.chat("ann")
        asked = ["b.example/?u=http://x", "localhost:80/a", " http://c.example ", "HTTPS://d.example", "about:blank"]
        for address in asked:
            chat("open", address=address)
        opened = ["https://b.example/?u=http://x", "https://localhost:80/a", "http://c.example", "HTTPS://d.example", "about:blank"]
        self.assertEqual(self.pages.opened, opened)

    def test_what_no_click_can_reach_is_not_clicked(self):
        chat = self.chat("ann")
        chat("look")
        for at, why in (("covered", "cover all of it"), ("under", "something else lies over it"), (None, "there is no 3")):
            self.pages.middle = at
            for tool, a in (("click", {}), ("type", {"text": "x"})):
                said, _, bad = chat(tool, number=3, **a)
                self.assertIn(why, said)
                self.assertTrue(bad)
        self.assertEqual((self.pages.mouse, self.pages.typed), ([], []))
        self.assertIn("words", chat("choose", number=3, option="a")[0], "a list is set without a click")
        self.pages.says["Picks"] = {"why": "that list has no such option"}
        self.assertEqual(chat("choose", number=3, option="a"), ("that list has no such option", [], True))

    def test_a_box_that_was_set_is_not_typed_in_too(self):
        chat = self.chat("ann")
        chat("look")
        self.pages.says["Sets"] = {"set": True}
        self.assertIn("words", chat("type", text="2026-12-26")[0])
        self.assertEqual(self.pages.typed, [])
        self.pages.says["Sets"] = {"why": "that box takes a date"}
        self.assertEqual(chat("type", text="soon"), ("that box takes a date", [], True))
        self.assertEqual(self.pages.typed, [])

    def test_scrolling_says_what_moved(self):
        chat = self.chat("ann")
        for moved, told in (({"moved": 0}, "Nothing moved"), ({"moved": -640, "part": True}, "A part of the page moved 640 pixels.")):
            self.pages.says["Scrolls"] = moved
            said, _, bad = chat("scroll")
            self.assertTrue(said.startswith(told) and "words" in said, said)
            self.assertFalse(bad)
        self.pages.says["Scrolls"] = {"moved": 640, "part": False}
        self.assertTrue(chat("scroll")[0].startswith("tab2"))
        self.pages.says["Scrolls"] = {"wheel": [5, 5, 640]}
        self.assertIn("was told to scroll", chat("scroll")[0])
        self.assertEqual(self.pages.mouse, ["mouseWheel"])

    def test_one_thing_can_be_read_whole_in_pieces(self):
        chat = self.chat("ann")
        chat("look")
        self.pages.held = "a" * page.ROOM + "bcd"
        self.assertTrue(chat("look", number=4)[0].endswith(f"a\n(3 letters more: browser_look with number 4 and start {page.ROOM})"))
        self.assertEqual(chat("look", number=4, start=page.ROOM)[0], "All of [4]:\nbcd")
        self.pages.held = None
        self.assertEqual(chat("look", number=9)[2], True)

    def test_a_click_that_worked_is_never_told_as_failed_when_the_page_moves_on(self):
        chat = self.chat("ann")
        chat("look")
        click = self.pages.dispatchMouseEvent
        for moving, told in ((4, "words"), (99, "The page keeps moving on")):
            self.pages.mouse = []
            self.pages.dispatchMouseEvent = lambda tab, a: self.pages.moves_on(click(tab, a), a, moving)
            page.TRIES, page.PAUSE = 3, 0.05
            said, _, bad = chat("click", x=1, y=1)
            self.assertIn(told, said)
            self.assertFalse(bad)
            self.assertEqual(self.pages.mouse, ["mouseMoved", "mousePressed", "mouseReleased"], "clicked once")

    def test_a_ninth_bot_gets_the_place_of_the_one_away_the_longest(self):
        chats = {f"bot{i}": self.chat(f"bot{i}") for i in range(8)}
        for chat in chats.values():
            chat("look")
        ninth = self.chat("ninth")
        said, _, bad = ninth("look")
        self.assertTrue(bad and "every screen is in use" in said, said)
        chats["bot2"]("look")
        del chats["bot2"], chats["bot5"], chat
        self.assertFalse(ninth("look")[2])
        self.assertNotIn("tab7", self.pages.tabs, "bot5's window")
        self.assertIn("tab4", self.pages.tabs, "bot2 was here later")
        shown = [self.tops(t) for t in self.pages.tabs]
        self.assertEqual(sorted(shown), [i * places.STEP for i in range(9)])

    def test_a_pop_up_stays_its_bots_when_the_first_tab_closes(self):
        cat = self.chat("cat")
        cat("look")
        popped = self.pages.add("tab2")
        cat("look")
        self.assertEqual(self.tops(popped), places.STEP)
        cat("tab", do="close", tab=1)
        del cat
        self.chat("dan")("look")
        self.assertEqual(sorted(self.tops(t) for t in self.pages.tabs), [0, places.STEP, 2 * places.STEP])
        self.assertIn(popped, self.chat("cat")("look")[0])

    def test_a_window_nobody_has_leaves_the_place_it_was_on(self):
        self.chat("cat")("look")
        lost = self.pages.add("tab2")
        self.pages.tops[self.pages.tabs[lost]["windowId"]] = places.STEP
        self.pages.closeTarget("", {"targetId": "tab2"})
        self.chat("dan")("look")
        self.assertEqual(self.tops(lost), 0)

    def test_the_owner_can_be_asked_for_with_a_box_open_or_before_any_page(self):
        asked, new = self.chat("ann"), self.chat("bob")
        asked("open", address="asks.example")
        for at, chat in enumerate((asked, new), 1):
            said, _, bad = chat("hand_over", why="a code")
            self.assertTrue(said.startswith("The owner can see your screen now") and not bad, said)
            with places.placed(["ann", "bob"][at - 1]) as had:
                self.assertEqual(had["at"], at)
        with self.assertRaisesRegex(page.Trouble, "no window open"):
            places.placed("cat").__enter__()

    def test_no_other_bot_gets_a_place_the_owner_sees(self):
        """Also when the bot is away, its windows are closed or the browser is another one."""
        self.chat("ann")("look")
        ann, before = self.chat("ann"), list(self.pages.tabs)
        with places.stays("ann", "seen"):
            for i in range(9):
                self.chat(f"bot{i}")("look")
            self.assertIn(before[-1], self.pages.tabs, "it is not closed for another bot")
            self.pages.closeTarget("", {"targetId": before[-1]})
            for name in ("two", "three"):
                kept = json.loads((places.RUN / "places.json").read_text())
                (places.RUN / "places.json").write_text(json.dumps({**kept, "browser": name}))
                self.chat("cat")("look")
                with places.placed("ann") as had, places.placed("cat") as others:
                    self.assertEqual((had["at"], others["at"]), (1, 2))
            self.assertIn("words", ann("look")[0])
            with places.placed("ann") as had:
                self.assertEqual((had["at"], len(had["windows"])), (1, 1), "it is on its own place again")

    def test_a_place_the_owner_no_longer_sees_is_free_once_its_windows_are_closed(self):
        self.chat("ann")("look")
        places.stays("ann", "seen").close()
        self.pages.closeTarget("", {"targetId": list(self.pages.tabs)[-1]})
        self.chat("bob")("look")
        with places.placed("bob") as had:
            self.assertEqual(had["at"], 1)

    def test_the_owner_waits_for_the_tool_in_use_and_no_other_one_starts(self):
        chat, busy, go_on = self.chat("ann"), threading.Event(), threading.Event()
        chat("look")

        def slow(tab, a):
            busy.set()
            go_on.wait(4)
            return {"data": "photo"}

        def take():
            with places.hold("ann", owner=True):
                order.append("the owner has it")
                self.assertIn("owner is using your screen", chat("look")[0])

        self.pages.captureScreenshot, order = slow, []
        tool = threading.Thread(target=lambda: order.append(self.tools.Desk("ann").use("browser_look", {})["content"][1]["data"]))
        tool.start()
        self.assertTrue(busy.wait(4))
        owner = threading.Thread(target=take)
        owner.start()
        time.sleep(0.2)
        self.assertEqual(order, [])
        said, _, bad = chat("look")
        self.assertTrue(bad and "owner is using your screen" in said, said)
        self.assertIn("words", self.chat("bob")("scroll")[0], "another bot goes on")
        go_on.set()
        owner.join()
        tool.join()
        self.assertEqual(sorted(order), ["photo", "the owner has it"])
        self.assertIn("words", chat("look")[0])

    def test_an_owner_who_waits_too_long_is_told_and_the_bot_goes_on(self):
        places.PATIENCE = 0.1
        self.addCleanup(setattr, places, "PATIENCE", 40)
        with places.hold("ann"), self.assertRaisesRegex(page.Trouble, "still busy"):
            places.hold("ann", owner=True).__enter__()
        places.hold("ann").__enter__()

    def test_a_new_chat_starts_on_the_tab_that_shows(self):
        self.chat("ann")("look")
        shown = self.pages.add("tab2")
        self.pages.hidden = {"tab2"}
        window = page.Window("ann")
        self.assertTrue(window.current().startswith(shown))

    def test_what_is_meant_for_one_page_is_never_done_on_another(self):
        acts = [("click", {"number": 1}), ("click", {"x": 1, "y": 1}), ("type", {"number": 1, "text": "x"}), ("type", {"text": "x"})]
        acts += [("choose", {"number": 1, "option": "a"}), ("key", {"key": "Enter"}), ("scroll", {"number": 1}), ("look", {"number": 1})]
        chat = self.chat("ann")

        def refused():
            for tool, a in acts:
                said, _, bad = chat(tool, **a)
                self.assertEqual((said, bad), ("this isn't the page you looked at last: look again first", True), tool)
            self.assertEqual((self.pages.mouse, self.pages.typed), ([], []))

        refused()
        chat("tab", do="new")
        opened = list(self.pages.tabs)
        self.pages.looks = dict.fromkeys(opened, "another chat's")
        refused()
        chat("look")
        self.pages.closeTarget("", {"targetId": opened[-1]})
        refused()
        chat("look")
        self.assertFalse(chat("click", number=1)[2])

    def test_a_click_waits_until_what_it_is_for_stays_under_the_pointer(self):
        chat = self.chat("ann")
        chat("look")
        once = ["mousePressed", "mouseReleased"]
        kinds = [
            ({"number": 1}, [True], ["mouseMoved", *once], None),
            ({"number": 1}, [False, True], ["mouseMoved"] * 2 + once, None),
            ({"number": 1}, [False] * 3, ["mouseMoved"] * 3, "nothing was clicked"),
            ({"x": 1, "y": 1}, [False], ["mouseMoved"], "nothing was clicked"),
            ({"number": 1, "twice": True}, [], ["mouseMoved", *once, *once], None),
            ({"number": 1, "twice": True}, [True, False], ["mouseMoved", *once], "Clicked once only"),
        ]
        for a, still, mouse, told in kinds:
            self.pages.mouse, self.pages.still = [], still
            said, _, bad = chat("click", **a)
            self.assertEqual((self.pages.mouse, bad), (mouse, told == "nothing was clicked"), said)
            self.assertIn(told or "words", said)

    def test_text_and_enter_go_only_where_the_cursor_was_found(self):
        chat = self.chat("ann")
        chat("look")
        self.pages.typing = [False]
        said, _, bad = chat("type", text="x")
        self.assertTrue(bad and "nothing was typed" in said, said)
        self.assertEqual(self.pages.typed, ["selectAll"])
        self.pages.typing = [True, False]
        said, _, bad = chat("type", text="x", enter=True)
        self.assertTrue(not bad and "Enter was not pressed" in said, said)
        self.assertEqual(self.pages.typed, ["selectAll", "selectAll", "x"])

    def test_enter_is_left_out_when_the_box_holds_something_else(self):
        chat = self.chat("ann")
        chat("look")
        for sets in (False, True):
            self.pages.says["Sets"] = {"set": sets}
            for enter in (True, False):
                self.pages.took, self.pages.pressed = [False], []
                said, _, bad = chat("type", text="5", enter=enter)
                self.assertTrue(not bad and said.startswith("The box doesn't hold that text") and "words" in said, said)
                self.assertEqual(("Enter was not pressed" in said, "Enter" in self.pages.pressed), (enter, False))
        self.pages.pressed = []
        chat("type", text="5", enter=True)
        self.assertIn("Enter", self.pages.pressed)

    def test_a_browser_that_died_is_there_again_at_the_next_use(self):
        chat = self.chat("ann")
        for tool, a in (("look", {}), ("open", {"address": "b.example"}), ("scroll", {})):
            chat("look")
            self.browser.die()
            said, _, bad = chat(tool, **a)
            self.assertIn("words", said)
            self.assertFalse(bad)
        self.assertEqual(self.pages.opened, ["https://b.example"], "opened once")
        self.browser.die()
        self.assertIn("look again first", chat("click", number=1)[0], "a number from before")
        self.assertEqual(self.pages.mouse, [])

    def test_what_a_browser_died_of_is_not_done_again(self):
        chat = self.chat("ann")
        chat("look")
        self.pages.dispatchMouseEvent = lambda tab, a: self.pages.mouse.append(a["type"]) or a["type"] == "mousePressed" and self.browser.die()
        said, _, bad = chat("click", number=1)
        self.assertTrue(bad and "may have been done or not" in said, said)
        self.assertFalse(chat("look")[2])
        self.assertEqual(self.pages.mouse, ["mouseMoved", "mousePressed"])

    def test_a_bot_with_a_long_name_has_a_window_too(self):
        for bot in ("a" * 255, "-"):
            self.assertIn("words", self.chat(bot)("look")[0])


class Display(unittest.TestCase):
    def test_what_a_stopped_display_left_behind_goes_before_a_new_one_starts(self):
        for running in (False, True):
            with tempfile.TemporaryDirectory() as folder:
                here = pathlib.Path(folder)
                (here / ".X11-unix").mkdir()
                left = [here / ".X1-lock", here / ".X11-unix/X1"]
                for file in left:
                    file.touch()
                does = {"pgrep": f"[ $2 != Xvfb ] || {'true' if running else 'false'}", "Xvfb": f"ls {left[0]} > {here}/xvfb"}
                for name in ("pgrep", "Xvfb", "openbox", "chromium", "sleep"):
                    (here / name).write_text(f"#!/bin/sh\n{does.get(name, 'true')}\n")
                    (here / name).chmod(0o755)
                script = pathlib.Path(IMAGE, "desktop").read_text().replace("/tmp/", f"{here}/").replace("/run/user/1000", folder)
                env = {"PATH": f"{here}:/usr/bin:/bin", "HOME": folder}
                subprocess.run(["sh", "-c", script], env=env, check=True, timeout=30)
                self.assertEqual([file.exists() for file in left], [running, running])


class Tools(unittest.TestCase):
    def ask(self, bot, *asked):
        lines = "".join(json.dumps({"jsonrpc": "2.0", "id": i, **a}) + "\n" for i, a in enumerate(asked))
        run = [sys.executable, "-I", f"{IMAGE}/browser", bot]
        return subprocess.run(run, input=lines, capture_output=True, text=True, timeout=30)

    def test_each_tool_says_what_it_does_and_needs(self):
        opened = {"method": "initialize", "params": {"protocolVersion": "2025-03-26"}}
        done = self.ask("scout", opened, {"method": "tools/list"}, {"method": "what"})
        hello, listed, odd = map(json.loads, done.stdout.splitlines())
        self.assertEqual(hello["result"]["protocolVersion"], "2025-03-26")
        self.assertIn("error", odd)
        for tool in listed["result"]["tools"]:
            self.assertTrue(tool["description"].endswith("."), tool)
            self.assertLessEqual(set(tool["inputSchema"]["required"]), set(tool["inputSchema"]["properties"]))

    def test_every_name_a_bot_can_have_is_let_in_and_no_other(self):
        """The same names as in `ids_are_lowercase_letters_digits_and_hyphens` of cooee-agents."""
        for bot in ("a", "7", "-", "-a", "a-", "a" * 64, "a" * 65, "a" * 255):
            done = self.ask(bot, {"method": "ping"})
            self.assertEqual((done.returncode, json.loads(done.stdout)["result"]), (0, {}), bot)
        for bot in ("", "A", "a_b", "a b", "a\n", "a.b", "../x", "é"):
            self.assertNotEqual(self.ask(bot).returncode, 0, bot)

    def test_the_owners_hold_stops_the_bot_and_only_that_bot(self):
        with tempfile.TemporaryDirectory() as run:
            places.RUN, scout = pathlib.Path(run), "scout" * 50
            with places.hold(scout), places.hold(scout):
                pass
            with places.hold(scout, owner=True), places.hold("robin"), self.assertRaisesRegex(page.Trouble, "owner is using your screen"):
                places.hold(scout).__enter__()
            with places.hold(scout):
                pass

    def test_places_never_overlap_on_the_display(self):
        size = re.search(r"-screen 0 (\d+)x(\d+)x", pathlib.Path(IMAGE, "desktop").read_text())
        self.assertEqual(tuple(map(int, size.groups())), (places.WIDE, places.PLACES * places.STEP))
        self.assertGreaterEqual(places.STEP, 2 * places.HIGH, "a menu fits in between")

    def test_wrong_fields_are_told_and_end_nothing(self):
        odd = [
            ("tab", {"do": "show", "tab": "1"}, "tab must be a whole number"),
            ("tab", {"do": "zap"}, "do is one of: new, show, close"),
            ("click", {"number": None}, "number must be a whole number"),
            ("click", {"number": True}, "number must be a whole number"),
            ("open", {"address": None}, "address must be text"),
            ("open", {}, "it needs address"),
            ("key", {"key": ["a"]}, "key must be text"),
            ("answer", {"yes": 1}, "yes must be true or false"),
            ("look", [1], "it needs its fields by name"),
        ]
        calls = [{"method": "tools/call", "params": {"name": f"browser_{n}", "arguments": a}} for n, a, _ in odd]
        done = self.ask("scout", *calls)
        got = [json.loads(line)["result"] for line in done.stdout.splitlines()]
        self.assertEqual([g["content"][0]["text"] for g in got], [why for _, _, why in odd])
        self.assertTrue(all(g["isError"] for g in got))


unittest.main(warnings="ignore")
