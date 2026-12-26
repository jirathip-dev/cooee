"""Tests the browser tools on real pages in a real Chrome. `tools_test.py <image folder>`; place/tests.rs runs it.
A Mac may have no Chrome: they are skipped there, and say so."""

import contextlib
import html
import importlib.machinery
import importlib.util
import pathlib
import shutil
import subprocess
import sys
import tempfile
import time
import unittest
import unittest.mock

IMAGE = sys.argv.pop(1)
sys.path.insert(0, IMAGE)
import page
import places
import wire

CHROMES = ("chromium", "chromium-browser", "google-chrome", "google-chrome-stable")
ON_A_MAC = (
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    *map(str, pathlib.Path.home().glob("Library/Caches/ms-playwright/chromium-*/chrome-mac*/*.app/Contents/MacOS/*")),
)
CHROME = next(filter(None, map(shutil.which, (*CHROMES, *ON_A_MAC))), None)
MENU = "<div id=menu hidden style='position:fixed;inset:0;background:#fff'><button style='width:100%;height:100%' onclick=\"hit('Remove')\">Remove</button></div>"
# A text box, and a button that gets the cursor as soon as text comes, if it MOVES.
PARTS = """const fill = (root, tell) => {
    root.innerHTML = `<style>* { position: fixed; left: 0; top: 0; width: 200px; height: 40px } button { top: 60px }</style><input><button>Remove</button>`;
    const box = root.querySelector('input'), gone = root.querySelector('button');
    box.oninput = () => { tell(box.value); if (MOVES) gone.focus(); };
    box.onkeydown = (e) => { if (e.key === 'Enter') tell('Enter'); };
    gone.onclick = () => tell('Remove'); };"""
START = """<!doctype html><meta charset=utf-8><body style="margin:0"><script>
var hits = [], hit = (name) => { hits.push(name); document.title = hits.join(); };</script>"""


@unittest.skipIf(CHROME is None and sys.platform == "darwin", "no Chrome on this Mac")
class Real(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory(ignore_cleanup_errors=True)
        self.addCleanup(folder.cleanup)
        self.folder, self.chrome = pathlib.Path(folder.name), None
        self.addCleanup(self.kill)
        page.RUN = places.RUN = self.folder
        page.PAUSE, page.HOVER = 0.25, 0.1
        page.on_display = lambda *does: b""
        page.browser = self.browser
        loader = importlib.machinery.SourceFileLoader("tools", f"{IMAGE}/browser")
        tools = importlib.util.module_from_spec(importlib.util.spec_from_loader("tools", loader))
        loader.exec_module(tools)
        self.desk = tools.Desk("ann")

    def browser(self):
        """What page.browser does in the image: gives the browser, started first when it isn't running."""
        port = self.folder / "me/DevToolsActivePort"
        if not self.chrome:
            port.unlink(missing_ok=True)
            quiet = ["--headless=new", "--no-sandbox", "--disable-gpu", "--no-first-run", "--use-mock-keychain", "--password-store=basic"]
            does = [CHROME, *quiet, "--remote-debugging-port=0", f"--user-data-dir={self.folder}/me", "about:blank"]
            self.chrome = subprocess.Popen(does, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        self.until(lambda: port.exists() and "\n" in port.read_text(), "Chrome started")
        return self.until(lambda: self.reached(int(port.read_text().split("\n")[0])), "Chrome answered")

    def reached(self, port):
        """The browser, or None while it is too busy starting to answer."""
        with contextlib.suppress(OSError):
            return wire.Browser(port)

    def until(self, done, what):
        """Waits for something that a busy computer can take long for, and gives it."""
        end = time.monotonic() + 60
        while not (got := done()):
            self.assertLess(time.monotonic(), end, what)
            time.sleep(0.1)
        return got

    def kill(self):
        if self.chrome:
            self.chrome.kill()
            self.chrome.wait()
            self.chrome = None

    def use(self, name, **a):
        got = self.desk.answer("tools/call", {"name": f"browser_{name}", "arguments": a})
        return got["content"][0]["text"], got.get("isError", False)

    def open(self, body, name="page"):
        file = self.folder / f"{name}.html"
        file.write_text(START + body)
        said, bad = self.use("open", address=file.as_uri())
        self.assertFalse(bad, said)
        return said

    def value(self, code):
        return self.desk.window.run(code, self.desk.window.current())

    def test_a_click_never_lands_on_what_comes_with_the_pointer(self):
        page.HOVER = 0.5
        shows = {"at once": "menu.hidden = false", "a moment later": "requestAnimationFrame(() => setTimeout(() => menu.hidden = false, 20))"}
        for when, show in shows.items():
            for a in ({"number": 1}, {"x": 40, "y": 40}):
                self.open(f"<button style='width:200px;height:80px' onmouseover=\"{show}\" onclick=\"hit('Order')\">Order</button>{MENU}")
                said, bad = self.use("click", **a)
                self.assertTrue(bad, f"{when} {a}: {said}")
                self.assertEqual(self.value("hits.join()"), "", f"{when} {a}")
        said, _ = self.use("look")
        self.assertIn("button: Remove", said)
        self.assertIn("Remove", self.use("click", x=40, y=40)[0].splitlines()[0], "what the bot sees there now can be clicked")

    def test_a_thing_that_moves_a_little_under_the_pointer_is_clicked(self):
        self.open("<style>button:hover{transform:translateY(12px)}</style><button style='height:20px' onclick=\"hit('Order')\">Order</button>")
        self.assertIn("Order (", self.use("click", number=1)[0])

    def test_the_second_click_needs_the_same_thing_as_the_first(self):
        self.open(f"<button style='width:200px;height:80px' onclick=\"hit('Order'); menu.hidden = false\">Order</button>{MENU}")
        said, bad = self.use("click", number=1, twice=True)
        self.assertEqual((said.splitlines()[0], bad), ("Clicked once only: after that something else was there.", False))
        self.assertEqual(self.value("hits.join()"), "Order")
        self.open("<button ondblclick=\"hit('Twice')\">Order</button>")
        self.use("click", number=1, twice=True)
        self.assertEqual(self.value("hits.join()"), "Twice")

    def test_typing_never_presses_what_is_no_text_box(self):
        self.open(
            """<form onsubmit="hit('Sent'); return false"><button>Send</button><input type=submit></form><a href="#x" onclick="hit('Link')">Link</a>
            <div role=combobox onclick="hit('Pick'); seek.focus()">Pick</div><input id=seek>
            <div contenteditable id=note>Note <a href="#y" onclick="hit('In')">In it</a></div>"""
        )
        for number in (0, 1, 2, 3, 4, 7):
            said, bad = self.use("type", number=number, text="x")
            self.assertTrue(bad, f"{number}: {said}")
        self.assertEqual(self.value("[hits.join(), seek.value, note.innerText.trim()]"), ["", "", "Note In it"])
        self.use("click", number=4)
        self.assertFalse(self.use("type", text="by the cursor")[1])
        self.assertFalse(self.use("type", number=6, text="All new")[1])
        self.assertEqual(self.value("[hits.join(), seek.value, note.innerText.trim()]"), ["Pick", "by the cursor", "All new"])

    def test_typing_never_goes_into_another_box(self):
        moves = {"focus": "onfocus='other.focus()'", "a later focus": "onfocus='setTimeout(() => other.focus(), 10)'", "a key": "onkeydown='other.focus()'", "a mark": "onselect='other.focus()'"}
        for why, move in moves.items():
            self.open(f"<input {move} value=mine id=one><input id=other value=kept>")
            said, bad = self.use("type", number=1, text="new", enter=True)
            self.assertTrue(bad, f"{why}: {said}")
            self.assertEqual(self.value("[one.value, other.value]"), ["mine", "kept"], why)

    def test_enter_is_pressed_only_in_the_box_that_was_filled_in(self):
        self.open("<input id=one oninput='gone.focus()'><button id=gone onclick=\"hit('Remove')\">Remove</button>")
        said, bad = self.use("type", number=1, text="new", enter=True)
        self.assertTrue(not bad and said.startswith("The text went in. Enter was not pressed"), said)
        self.assertEqual(self.value("[one.value, hits.join()]"), ["new", ""])
        self.open("<input id=one maxlength=2 oninput='gone.focus()'><button id=gone onclick=\"hit('Remove')\">Remove</button>")
        said, bad = self.use("type", number=1, text="new", enter=True)
        self.assertTrue(not bad and said.startswith("The box doesn't hold") and "the cursor had left" in said, said)
        self.assertEqual(self.value("[one.value, hits.join()]"), ["ne", ""])
        self.open("<form onsubmit=\"hit('Sent ' + one.value); return false\"><input id=one value=old></form>")
        self.assertIn("Sent new (", self.use("type", number=1, text="new", enter=True)[0])

    def test_enter_is_not_pressed_where_no_script_sees_which_box_has_the_cursor(self):
        framed = f"<body><script>{PARTS} fill(document.body, (what) => parent.postMessage(what, '*'))</script>"
        hidden = f"<script>{PARTS} fill(part.attachShadow({{ mode: 'closed' }}), hit)</script>"
        wholes = {
            "a page of another site": f"<iframe sandbox=allow-scripts srcdoc=\"{html.escape(framed)}\"></iframe><script>onmessage = (e) => hit(e.data)</script>",
            "a component that hides its parts": f"<x-part id=part style='display:block'></x-part>{hidden}",
            "one that is an editor as well": f"<x-part id=part style='display:block' contenteditable></x-part>{hidden}",
            "a plain element that hides its parts": f"<div id=part></div>{hidden}",
            "a plain editor that hides its parts": f"<div id=part contenteditable></div>{hidden}",
            "one in an open component": f"<div id=outer></div><script>outer.attachShadow({{ mode: 'open' }}).innerHTML = '<p contenteditable></p>'; var part = outer.shadowRoot.firstChild</script>{hidden}",
            "one in a page of the same site": f"<iframe srcdoc=\"{html.escape(f'<body><section id=part contenteditable></section><script>const hit = parent.hit</script>{hidden}')}\"></iframe>",
        }
        for what, whole in wholes.items():
            for moves in ("true", "false"):
                self.open(whole.replace("MOVES", moves))
                self.assertFalse(self.use("click", x=50, y=20)[1])
                said, bad = self.use("type", text="new", enter=True)
                self.assertTrue(not bad and "Enter was not pressed" in said.splitlines()[0], f"{what}: {said}")
                self.until(lambda: self.value("hits.length"), "the page heard of the text")
                self.assertEqual(self.value("hits.join()"), "new", what)
            said, bad = self.use("type", text="new")
            self.assertTrue(not bad and "browser_look shows it" in said and "Enter" not in said.splitlines()[0], f"{what}: {said}")
            self.assertFalse(self.use("key", key="Enter")[1])
            self.until(lambda: "Enter" in self.value("hits"), "the page heard of the key")
            self.assertEqual(self.value("hits.join()"), "new,new,Enter", f"{what}: the bot can press it by itself")

    def test_enter_is_not_pressed_where_the_text_makes_an_editor_hide_its_parts(self):
        late = "note.oninput = () => { if (!hits.length) { hit('new'); fill(note.attachShadow({ mode: 'closed' }), hit, true); } }"
        starts = PARTS.replace("(root, tell) => {", "(root, tell, now) => {").replace("gone.onclick", "if (now) gone.focus(); gone.onclick")
        self.open(f"<div id=note contenteditable style='height:40px'></div><script>{starts.replace('MOVES', 'true')} {late}</script>")
        said, bad = self.use("type", number=1, text="new", enter=True)
        self.assertTrue(not bad and "Enter was not pressed" in said.splitlines()[0], said)
        self.assertEqual(self.value("hits.join()"), "new")

    def test_enter_is_pressed_in_an_editor_that_hides_nothing(self):
        for tag in ("div", "x-note"):
            self.open(f"<{tag} contenteditable id=note style='display:block' onkeydown=\"if (event.key === 'Enter') hit(note.innerText)\"></{tag}>")
            said, bad = self.use("type", number=1, text="new", enter=True)
            self.assertFalse(bad or "Enter was not pressed" in said, said)
            self.assertEqual(self.value("hits.join()"), "new", tag)

    def test_enter_is_pressed_in_a_box_that_a_script_sees_inside_another_thing(self):
        wholes = {
            "a page of the same site": f"<iframe srcdoc=\"{html.escape(f'<body><script>{PARTS} fill(document.body, parent.hit)</script>')}\"></iframe>",
            "an open component": f"<x-part id=part style='display:block'></x-part><script>{PARTS} fill(part.attachShadow({{ mode: 'open' }}), hit)</script>",
        }
        for what, whole in wholes.items():
            for moves, hits in (("true", "new"), ("false", "new,Enter")):
                self.open(whole.replace("MOVES", moves))
                self.use("click", x=50, y=20)
                said, bad = self.use("type", text="new", enter=True)
                self.assertFalse(bad, f"{what}: {said}")
                self.assertEqual((self.value("hits.join()"), "Enter was not pressed" in said), (hits, moves == "true"), what)

    def typed_and_sent(self, box, **a):
        """Types in `box`, the only one on a page where Enter sends what it holds. Gives what the bot was told and what was sent."""
        page.PAUSE = 0.02
        self.open(
            f"""<script>const held = (e) => e.value ?? e.innerText, back = (e, old) => e.value === undefined ? e.innerText = old : e.value = old;
            onkeydown = (e) => {{ if (e.key === 'Enter') {{ e.preventDefault(); hit('Sent ' + held(box)); }} }}</script>{box}"""
        )
        said, bad = self.use("type", enter=True, **a)
        self.assertFalse(bad, f"{box}: {said}")
        return said, self.value("hits.join()")

    def test_enter_never_sends_what_was_not_typed(self):
        page.HOVER = 0.4
        no = 'onbeforeinput="event.preventDefault()"'
        cases = {
            "cut": ("<input id=box value=Alex maxlength=4>", "Alexa"),
            "cut in a text area": ("<textarea id=box maxlength=4>Alex</textarea>", "Alexa"),
            "turned down": (f"<input id=box value=Alex {no}>", "Alexa"),
            "turned down in an editor": (f"<div id=box contenteditable {no}>Alex</div>", "Alexa"),
            "only the new text turned down": ("<input id=box value=Alex onbeforeinput=\"if (event.inputType === 'insertText') event.preventDefault()\">", "Alexa"),
            "put back": ("<input id=box value=Alex oninput=\"back(this, 'Alex')\">", "Alexa"),
            "put back a moment later": ("<input id=box value=Alex oninput=\"setTimeout(() => back(this, 'Alex'), 20)\">", "Alexa"),
            "put back in an editor": ("<div id=box contenteditable oninput=\"back(this, 'Alex')\">Alex</div>", "Alexa"),
            "made longer": ("<input id=box oninput=\"back(this, 'Alexander')\">", "Alex"),
            "a password": ("<input id=box type=password maxlength=4>", "secret"),
            "a date put back": ("<input id=box type=date value=2026-01-01 oninput=\"back(this, '2026-01-01')\">", "2026-12-26"),
            "a number put back": ("<input id=box type=number value=1 onchange=\"back(this, '1')\">", "100"),
        }
        for why, (box, text) in cases.items():
            said, sent = self.typed_and_sent(box, number=1, text=text)
            self.assertTrue(said.startswith("The box doesn't hold that text") and "Enter was not pressed" in said, f"{why}: {said}")
            self.assertEqual(sent, "", why)
            self.assertNotIn("secr", said)
        self.assertFalse(self.use("key", key="Enter")[1])
        self.assertEqual(self.value("hits.join()"), "Sent 1", "the bot can press it by itself")

    def test_enter_never_sends_what_was_not_added(self):
        for kind, old, text in (("text", "Alexa", "a"), ("email", "aa", "aa"), ("email", "Alex", "x")):
            for by in ({"number": 1}, {}):
                box = f"<input id=box type={kind} value={old} maxlength={len(old + text) - 1} autofocus>"
                said, sent = self.typed_and_sent(box, text=text, replace=False, **by)
                self.assertTrue(said.startswith("The box doesn't hold") and not sent, f"{box} {by}: {said}")

    def test_enter_never_sends_new_text_without_the_old(self):
        page.HOVER = 0.4
        number, cursor, last = {"number": 1}, {}, 'autofocus onfocus="this.setSelectionRange?.(9, 9)"'
        cases = {
            "cleared as the cursor comes": ("<input id=box value=10 onfocus=\"back(this, '')\">", number),
            "cleared in a text area": ("<textarea id=box onfocus=\"back(this, '')\">10</textarea>", number),
            "cleared in an editor": ("<div id=box contenteditable onfocus=\"back(this, '')\">10</div>", number),
            "cleared in a number box": ("<input id=box type=number value=10 onfocus=\"back(this, '')\">", number),
            "only the new kept": (f"<input id=box value=10 {last} oninput=\"back(this, '5')\">", cursor),
            "only the new kept in an address": ("<input id=box type=email value=10 autofocus oninput=\"back(this, '5')\">", cursor),
            "only the new kept in an editor": ("<div id=box contenteditable autofocus oninput=\"back(this, '5')\">10</div>", cursor),
            "typed over what was marked": ("<input id=box value=10 autofocus onfocus=\"this.select()\">", cursor),
            "put elsewhere": (f"<input id=box value=10 {last} oninput=\"back(this, '150')\">", cursor),
        }
        for why, (box, by) in cases.items():
            said, sent = self.typed_and_sent(box, text="5", replace=False, **by)
            self.assertTrue(said.startswith("The box doesn't hold that text") and "Enter was not pressed" in said, f"{why}: {said}")
            self.assertEqual(sent, "", why)
        for by in (number, cursor):
            self.assertEqual(self.typed_and_sent(f"<input id=box value=10 {last}>", text="5", replace=False, **by)[1], "Sent 105")

    def test_enter_never_sends_words_or_lines_run_together(self):
        for old, text, new, replace in (
            ("Send to", " Alex Smith", "Send toAlex Smith", False),
            ("Send to", " Alex Smith", "Send to AlexSmith", False),
            ("Send to", " Alex Smith", "Sendto Alex Smith", False),
            ("Recipient: ", "Ann Lee", "Recipient: AnnLee", False),
            ("", "John\nSmith", "John Smith", True),
        ):
            said, sent = self.typed_and_sent(f"<div id=box contenteditable oninput=\"back(this, '{new}')\">{old}</div>", number=1, text=text, replace=replace)
            self.assertTrue(said.startswith("The box doesn't hold") and not sent, f"{new}: {said}")
        for old, text, sends in (("Send to", " Alex Smith", "Send to Alex Smith"), ("Send to ", "Alex", "Send toAlex"), ("", "John\nSmith", "John\nSmith")):
            self.assertEqual(self.typed_and_sent(f"<div id=box contenteditable>{old}</div>", number=1, text=text, replace=False)[1], f"Sent {sends}")

    def test_typing_never_presses_a_box_that_becomes_a_button(self):
        for on in ("mouseover", "mousemove", "pointerdown", "mousedown", "mouseup", "focus"):
            for tag in ("p", "label"):
                self.open(
                    f"""<form onsubmit="hit('Submitted'); return false"><{tag}><input id=box style="width:200px" value=10
                    on{on}="this.type = 'submit'" onclick="hit('Clicked')"></{tag}></form>"""
                )
                said, bad = self.use("type", number=1, text="5")
                self.assertEqual(self.value("hits.join()"), "", f"{on} in a {tag}: {said}")
                self.assertEqual((bad, self.value("box.value")), (True, "10") if on == "focus" else (False, "5"), f"{on} in a {tag}: {said}")

    def test_a_click_never_presses_a_box_that_became_a_button(self):
        for kind in ("text", "checkbox"):
            for a in ({"number": 1}, {"x": 20, "y": 20}):
                self.open(
                    f"""<form onsubmit="hit('Submitted'); return false"><input type={kind} style="margin:0;width:200px;height:40px"
                    onmouseover="this.type = 'submit'"></form>"""
                )
                said, bad = self.use("click", **a)
                self.assertTrue(bad and "nothing was clicked" in said, f"{kind} {a}: {said}")
                self.assertEqual(self.value("hits.join()"), "", f"{kind} {a}")
                self.use("look")
                self.use("click", number=1)
                self.assertEqual(self.value("hits.join()"), "Submitted", "what the bot was told is a button can be clicked")

    def test_enter_never_presses_a_box_that_became_a_button(self):
        for kind, text in (("text", "new"), ("number", "5")):
            self.open(f"<input id=box type={kind} oninput=\"this.type = 'button'\" onclick=\"hit('Remove')\">")
            self.value("box.focus()")
            said, bad = self.use("type", text=text, enter=True)
            self.assertTrue(not bad and "Enter was not pressed" in said, said)
            self.assertEqual(self.value("hits.join()"), "", kind)

    def test_enter_sends_what_was_typed(self):
        boxes = {
            "a box": "<input id=box value=old autofocus>",
            "an address": "<input id=box type=email value=old autofocus>",
            "a text area": "<textarea id=box autofocus>old</textarea>",
            "an editor": "<div id=box contenteditable autofocus><p>old</p></div>",
        }
        for what, box in boxes.items():
            for by in ({"number": 1}, {}):
                for replace, text, want in ((True, "new", ["new"]), (False, "new", ["oldnew", "newold"]), (True, "", [""])):
                    said, sent = self.typed_and_sent(box, text=text, replace=replace, **by)
                    self.assertNotIn("Enter was not pressed", said, f"{what} {by} {text}")
                    self.assertIn(sent.removeprefix("Sent ").strip(), want, f"{what} {by} {text}")
                    self.assertTrue(sent.startswith("Sent"), f"{what} {by} {text}")
        for box in (boxes["a text area"], boxes["an editor"]):
            for replace in (True, False):
                said, sent = self.typed_and_sent(box, number=1, text="two  words \r\n\nand a line ", replace=replace)
                self.assertNotIn("Enter was not pressed", said, f"{box} {replace}: {sent!r}")
        for kind, text in (("date", "2026-12-26"), ("number", "12.50"), ("range", "20"), ("color", "#FF8800")):
            self.assertTrue(self.typed_and_sent(f"<input id=box type={kind}>", number=1, text=text)[1].startswith("Sent"), kind)

    def test_a_long_text_is_added_to_without_delay(self):
        self.open("<textarea id=box></textarea>")
        self.value("box.value = 'ab'.repeat(100000), box.focus(), box.setSelectionRange(100000, 100000)")
        start = time.monotonic()
        self.assertNotIn("The box doesn't hold", self.use("type", text="aba", replace=False)[0])
        self.assertLess(time.monotonic() - start, 10)
        self.assertEqual(self.value("box.value.length"), 200003)

    def test_numbers_are_for_the_page_and_tab_they_were_told_of(self):
        gone = "this isn't the page you looked at last: look again first"
        self.open("<button onclick=\"hit('First')\">First</button><input id=box value=kept>")
        first = self.desk.window.tab
        self.use("tab", do="new")
        self.open("<button>Second</button><input>", "second")
        self.desk.window.close(self.desk.window.tab)
        for tool, a in (("click", {"number": 1}), ("click", {"x": 20, "y": 10}), ("type", {"number": 2, "text": "x"}), ("key", {"key": "Tab"})):
            self.assertEqual(self.use(tool, **a), (gone, True), tool)
        self.assertEqual((self.desk.window.tab, self.value("[hits.join(), box.value]")), (first, ["", "kept"]))
        self.use("look")
        self.assertIn("First (", self.use("click", number=1)[0])
        self.value("window.old = true; location.reload()")
        self.until(lambda: self.value("!window.old && document.readyState") == "complete", "the page is new")
        self.assertEqual(self.use("click", number=1), (gone, True))
        self.assertEqual(self.value("hits.join()"), "")

    def test_typing_in_an_editor_never_presses_what_is_in_or_over_it(self):
        inside = {
            "a button": "<button contenteditable=false onclick=\"hit('Remove')\">Remove</button>",
            "what no script can tell takes clicks": "<b id=x contenteditable=false>Remove</b><script>x.addEventListener('click', () => hit('Remove'))</script>",
            "a label": "<label for=tick>Remove</label>",
            "a page": "<iframe srcdoc=\"<body onclick=&quot;parent.hit('Remove')&quot;>\"></iframe>",
        }
        for what, thing in inside.items():
            self.open(f"<div contenteditable id=note style='display:inline-block'>{thing}</div><br><input type=checkbox id=tick onclick=\"hit('Remove')\">")
            said, bad = self.use("type", number=1, text="new")
            self.assertFalse(bad, f"{what}: {said}")
            self.assertEqual(self.value("[hits.join(), note.innerText.trim()]"), ["", "new"], what)
        self.open(f"<div contenteditable id=note style='display:inline-block'>{inside['a button']}</div>")
        self.assertIn("cover all of it", self.use("click", number=1)[0])
        self.open("<div contenteditable id=note>kept</div><div style='position:fixed;inset:0;background:#fff'>Over</div>")
        self.assertIn("something else lies over it", self.use("type", number=1, text="new")[0])
        over = "<button style='position:absolute;inset:0' onclick=\"hit('Remove'); return false\">Remove</button>"
        self.open(f"<label style='position:relative;display:inline-block'><input id=note value=kept>{over}</label>")
        for tool, a in (("click", {}), ("type", {"text": "new"})):
            self.assertTrue(self.use(tool, number=1, **a)[1], tool)
        self.assertEqual(self.value("[hits.join(), note.value]"), ["", "kept"])

    def test_an_editor_in_a_window_behind_another_takes_text(self):
        self.open("<div contenteditable id=note>old</div>")
        other = type(self.desk)("bob")
        other.answer("tools/call", {"name": "browser_open", "arguments": {"address": "about:blank"}})
        self.assertFalse(self.use("type", number=1, text="new")[1])
        self.assertEqual(self.value("note.innerText"), "new")

    def test_text_that_replaces_nothing_goes_after_what_is_there(self):
        self.open(f"<div contenteditable id=note>{'word ' * 300}<p>end</p></div><textarea id=area>{'line&#10;' * 9}end</textarea>")
        for number in (1, 2):
            self.assertFalse(self.use("type", number=number, text=" more", replace=False)[1])
        self.assertEqual(self.value("[note.innerText.trim().slice(-8), area.value.slice(-8)]"), ["end more"] * 2)

    def three_tabs(self):
        """Keep, Popup and Draft, the last with work that isn't saved. Gives their targets."""
        tabs = []
        for name in ("Keep", "Popup", "Draft"):
            if tabs:
                self.use("tab", do="new")
            self.open(f"<title>{name}</title><textarea></textarea>", name)
            tabs.append(self.desk.window.tab)
        self.assertIn("Tabs: 1. Keep | 2. Popup | 3. Draft", self.use("type", number=1, text="Unsaved")[0])
        return tabs

    def closes_itself(self, target):
        window = self.desk.window
        window.run("window.close()", window.session(target))
        self.until(lambda: target not in [t["targetId"] for t in window.tabs()], "the tab closed")

    def test_the_number_of_a_tab_is_for_the_one_it_was_told_of(self):
        keep, popup, draft = self.three_tabs()
        self.closes_itself(popup)
        for do in ("close", "show"):
            self.assertEqual(self.use("tab", do=do, tab=2), ("tab 2 has closed since you looked: look again first", True))
        self.assertEqual([t["targetId"] for t in self.desk.window.tabs()], [keep, draft])
        self.assertIn("Tabs: 1. Keep | 2. Draft", self.use("tab", do="show", tab=3)[0], "the other numbers still hold")
        self.assertEqual((self.desk.window.tab, self.value("document.querySelector('textarea').value")), (draft, "Unsaved"))
        self.assertFalse(self.use("tab", do="close", tab=1)[1])
        self.assertEqual([t["targetId"] for t in self.desk.window.tabs()], [draft])

    def test_another_page_is_never_left_for_the_one_that_closed(self):
        keep, popup, draft = self.three_tabs()
        self.use("tab", do="show", tab=2)
        self.closes_itself(popup)
        for tool, a in (("open", {"address": "about:blank"}), ("back", {})):
            self.assertEqual(self.use(tool, **a), ("this isn't the page you looked at last: look again first", True), tool)
        window = self.desk.window
        self.assertEqual([t["title"] for t in window.tabs()], ["Keep", "Draft"])
        self.assertEqual(window.run("document.querySelector('textarea').value", window.session(draft)), "Unsaved")
        self.use("look")
        self.assertFalse(self.use("open", address="about:blank")[1])

    def test_the_owner_can_be_asked_for_while_a_question_box_shows(self):
        self.open("")
        self.value("void setTimeout(() => prompt('The code?'), 50)")
        self.until(lambda: "The code?" in self.use("look")[0], "the box shows")
        said, bad = self.use("hand_over", why="a code")
        self.assertTrue(not bad and said.startswith("The owner can't see or use your window yet"), said)
        self.assertFalse(self.use("answer", yes=False)[1])

    def test_a_browser_that_is_slow_to_start_is_waited_for(self):
        real, busy = wire.Browser, [TimeoutError, ConnectionRefusedError]

        def slow(port):
            if busy:
                raise busy.pop(0)
            return real(port)

        with unittest.mock.patch.object(wire, "Browser", slow):
            self.assertIn("Slow", self.open("<p>Slow</p>"))
        self.assertEqual(busy, [])

    def test_a_killed_browser_is_back_at_the_next_use(self):
        self.open("<p>Before</p>")
        self.kill()
        said, bad = self.use("look")
        self.assertTrue(not bad and "about:blank" in said, said)
        self.kill()
        self.assertIn("After", self.open("<p>After</p>"))


unittest.main(warnings="ignore")
