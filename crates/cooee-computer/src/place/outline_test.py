"""Tests the scripts the browser tools run on a page (outline.js, fill.js, choose.js and scroll.js), on real pages in Chrome or, on a Mac, in the system's own WebKit.
`outline_test.py <image folder>`; place/tests.rs runs it."""

import concurrent.futures
import html
import json
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile
import unittest

IMAGE = pathlib.Path(sys.argv.pop(1))
CHROMES = ("chromium", "chromium-browser", "google-chrome", "google-chrome-stable")
PARTS = """<!doctype html><meta charset="utf-8"><title>Test</title><script>
const part = (name, inside) => customElements.define(name, class extends HTMLElement {
  constructor() { super(); this.attachShadow({ mode: 'open' }).innerHTML = inside; } });
part('my-card', '<section><b>Head</b><slot></slot><slot name="foot">No foot</slot></section>');
part('my-button', '<button>Go: <slot></slot></button>');
part('my-outer', '<my-button><slot></slot></my-button>');
part('my-plain', '<slot></slot>');
</script>"""
# Tells the outline, what is under the spot to click of each numbered thing, and what came of `DOES`.
TELL = """<script>{ let got;
try {
  const outline = OUTLINE, fill = FILL, choose = CHOOSE, scroll = SCROLL;
  got = outline(0, 9999);
  const all = globalThis.cooee, spot = (e) => all.middle(e);
  const under = (at) => typeof at === 'string' ? at : document.elementFromPoint(...at)?.closest('[id]')?.id;
  got.hits = all.map((e) => under(spot(e)));
  got.did = DOES;
} catch (error) { got = { ...got, hits: String(error) }; }
const said = document.createElement('pre'); said.id = 'said'; said.textContent = JSON.stringify(got); document.body.append(said); }</script>"""
WEBKIT = """ObjC.import('WebKit');
function run([page]) {
  const spin = () => $.NSRunLoop.currentRunLoop.runUntilDate($.NSDate.dateWithTimeIntervalSinceNow(0.02));
  const view = $.WKWebView.alloc.initWithFrameConfiguration($.NSMakeRect(0, 0, 1280, 800), $.WKWebViewConfiguration.alloc.init);
  view.loadHTMLStringBaseURL($.NSString.stringWithContentsOfFileEncodingError(page, 4, null), $.NSURL.URLWithString('about:blank'));
  for (const end = Date.now() + 30000; Date.now() < end;) {
    let said = null;
    view.evaluateJavaScriptCompletionHandler("document.querySelector('#said')?.textContent || ''", (r) => { said = r.isNil() ? '' : r.js; });
    while (said === null) spin();
    if (said) return said;
    spin();
  }
}"""


def look(page, does="null"):
    tell = TELL.replace("DOES", does)
    for name in ("outline", "fill", "choose", "scroll"):
        tell = tell.replace(name.upper(), (IMAGE / f"{name}.js").read_text().strip())
    chrome = next(filter(None, map(shutil.which, CHROMES)), None)
    with tempfile.TemporaryDirectory() as folder:
        file = pathlib.Path(folder, "page.html")
        file.write_text(PARTS + page + tell)
        if chrome:
            quiet = ["--headless=new", "--no-sandbox", "--disable-gpu", "--no-first-run", f"--user-data-dir={folder}/me"]
            does = [chrome, *quiet, "--window-size=1280,800", "--dump-dom", file.as_uri()]
        elif sys.platform == "darwin":
            does = ["osascript", "-l", "JavaScript", "-e", WEBKIT, str(file)]
        else:
            raise AssertionError("this test needs Chrome or Chromium")
        ran = subprocess.run(does, stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=90)
    said = re.search(r'<pre id="said">(.*?)</pre>', ran.stdout, re.S) if chrome else None
    if ran.returncode or chrome and not said:
        raise AssertionError(f"the page said nothing: {ran.stdout}{ran.stderr}")
    return json.loads(html.unescape(said[1]) if said else ran.stdout)


class Outline(unittest.TestCase):
    maxDiff = None

    def test_what_shows_is_told_and_can_be_clicked(self):
        got = look(
            """<div style="display:contents"><p>In contents</p><button id=buy>Buy now</button></div>
            <div style="display:contents;visibility:hidden">Hidden <button>Hidden too</button></div>
            <div style="display:none">Gone <button>Gone too</button></div>
            <my-card><p>Slotted text</p><button id=slotted>Slotted button</button></my-card>
            <my-button id=send>Send <b>order</b></my-button><my-outer id=twice>Twice in</my-outer>
            <h2><my-plain><a id=news href="/news">News</a></my-plain></h2><h2><my-plain>Plain head</my-plain></h2>
            <p>one<br>two <span style="display:contents">three</span></p>
            <label>Agree <input id=agree type=checkbox></label><button id=cart><img alt="Cart" width=20 height=20></button>
            <a id=bare href="/x" style="display:contents"><div style="margin-top:2000px">Bare link</div></a>
            <button id=words style="display:contents">Only words</button>"""
        )
        lines = [
            "In contents", "[1] button: Buy now",
            "Head", "Slotted text", "[2] button: Slotted button", "No foot",
            "[3] button: Go: Send order", "[4] button: Go: Twice in",
            "## News", "[5] link: News", "## Plain head",
            "one", "two three",
            "Agree", "[6] tick box: Agree (off)", "[7] button: Cart",
            "[8] link, below: Bare link", "[9] button, below: Only words",
        ]
        self.assertEqual(got["text"].splitlines(), lines)
        self.assertEqual(got["hits"], ["buy", "slotted", "send", "twice", "news", "agree", "cart", "bare", "words"])

    def test_what_is_in_a_thing_to_click_is_told_too(self):
        got = look(
            """<div id=card onclick="0" style="padding:20px"><p>Order form for item 1</p><label>Name <input id=name></label>
              <button id=send>Send</button> <a id=terms href="/two">Terms</a><p>"""
            + "word " * 80
            + """TAIL</p></div>
            <table><tr id=row onclick="0"><td style="padding:0 90px">Row <button id=delete>Delete</button></td></tr></table>
            <div id=wrap role=button><button id=only style="display:block;width:100%">Only</button></div>
            <div id=pick role=combobox><input id=find aria-label=Find></div>
            <div id=plain onclick="0">Plain</div>
            <input type=submit id=go value="Go now"><input type=reset id=reset>"""
        )
        lines = got["text"].splitlines()
        order = "Order form for item 1 Name Send Terms " + "word " * 9
        self.assertEqual(lines[0], f"[1] button, with more in it: {order[:80]}…")
        self.assertEqual(lines[1:6], ["Order form for item 1", "Name", "[2] text box: Name", "[3] button: Send", "[4] link: Terms"])
        self.assertTrue(lines[6].endswith("word TAIL"))
        self.assertEqual(lines[7:10], ["[5] button, with more in it: Row Delete", "Row", "[6] button: Delete"])
        self.assertEqual(lines[10:12], ["[7] button, with more in it: Only", "[8] button: Only"])
        self.assertEqual(lines[12:14], ["[9] combobox, with more in it: ", "[10] text box: Find"])
        self.assertEqual(lines[14:], ["[11] button: Plain", "[12] button: Go now", "[13] button: Reset"])
        hits = ["card", "name", "send", "terms", "row", "delete", "covered", "only"]
        self.assertEqual(got["hits"][:8], hits, "a click on a row never lands on its Delete")

    def test_a_click_never_lands_on_what_is_beside_or_over_a_thing(self):
        words = " ".join(f"word{i}" for i in range(9))
        links = "".join(f"some text {'x' * (i % 13)} <a id=l{i} href='/{i}'>link {i} of a few words</a> <a id=s{i} href='/s{i}'>s{i}</a> " for i in range(60))
        got = look(
            f"""<div style="font:16px monospace;width:600px">Some words that come first and fill nearly <a id=one href="/one">one two three four five six</a>
              <a id=two href="/two">wrong two is a longer link</a> tail</div><div style="font:16px monospace;width:640px">{links}</div>
            <a id=float href="/f"><img alt=Float width=40 height=40 style="float:left"></a><br clear=all>
            <div style="position:relative"><button id=under>Under</button><div style="position:absolute;inset:0;background:#fff">Over</div></div>
            <div style="position:relative;width:200px"><button id=half style="width:200px">Half</button><div style="position:absolute;inset:0 0 0 45%">Over</div></div>
            <label id=fake style="position:relative;display:inline-block"><input id=tick type=checkbox><span style="position:absolute;inset:0;background:#fff"></span></label>
            <button id=worded><label>{words}</label></button>
            <div onclick="0" style="display:inline-block"><button id=deep style="display:block;margin:0"><label>Deep</label></button></div>
            <div contenteditable style="display:inline-block"><button contenteditable=false id=edited style="display:block;margin:0">Edited</button></div>
            <div onclick="0" style="display:inline-block;line-height:0"><iframe></iframe></div>"""
        )
        links = [f"{kind}{i}" for i in range(60) for kind in "ls"]
        self.assertEqual(got["hits"], ["one", "two", *links, "float", "under", "half", "fake", "worded", "covered", "deep", "covered", "edited", "covered"])

    def test_things_made_to_work_like_tick_boxes_say_whether_they_are_on(self):
        got = look(
            """<div role=radio aria-checked=true>Small</div><div role=radio aria-checked=false>Large</div>
            <div role=menuitemcheckbox aria-checked=true>Grid</div><div role=menuitemradio>Left</div>
            <span role=checkbox aria-checked=mixed>All</span><button role=switch aria-checked=false onclick="this.setAttribute('aria-checked', true)">Alerts</button>
            <input type=checkbox role=switch aria-label=Sound checked><button aria-pressed=true>Bold</button>
            <div role=tab aria-selected=true>One</div><div role=tab aria-selected=false aria-disabled=true>Two</div>""",
            "(all[5].click(), outline(0, 9999).text.split('\\n')[5])",
        )
        lines = [
            "[1] choice: Small (on)", "[2] choice: Large (off)", "[3] tick box: Grid (on)", "[4] choice: Left (off)",
            "[5] tick box: All (partly on)", "[6] switch: Alerts (off)", "[7] tick box: Sound (on)", "[8] button: Bold (on)",
            "[9] button: One (selected)", "[10] button: Two (off limits)",
        ]
        self.assertEqual(got["text"].splitlines(), lines)
        self.assertEqual(got["did"], "[6] switch: Alerts (on)")

    def test_a_form_whose_boxes_are_named_like_its_own_parts_is_told(self):
        names = ("title", "name", "labels", "placeholder", "type", "value", "disabled", "href")
        got = look("<form onclick='0'>" + "".join(f"<input name={n}>" for n in names) + "</form><form name=title></form>")
        self.assertEqual(got["text"].splitlines(), ["[1] button, with more in it: ", *(f"[{i}] text box: {n}" for i, n in enumerate(names, 2))])
        self.assertEqual(got["title"], "")

    def test_a_list_for_several_tells_and_keeps_all_that_is_picked(self):
        many = "".join(f"<option selected>C{i}</option>" for i in range(25))
        got = look(
            f"""<select id=some multiple aria-label=Some><option selected>a</option><option selected>b</option><option>c  d</option></select>
            <select multiple aria-label=None><option>a</option></select><select id=one aria-label=One><option>a</option><option>b</option></select>
            <select multiple aria-label=Many>{many}</select><button>Go</button>""",
            """(() => {
              const now = (e) => [...e.selectedOptions].map((o) => o.text).join(), news = [];
              document.addEventListener('change', (event) => news.push(event.target.id));
              const pick = (n, option) => choose(n, option).why ?? now(all[n - 1]);
              return [pick(1, 'c d'), pick(1, 'a'), pick(3, 'b'), pick(3, 'b'), pick(3, 'x'), pick(5, 'x'), pick(99, 'x'), news.join(), all.whole(all[1]), all.whole(all[0])];
            })()""",
        )
        lines = got["text"].splitlines()
        self.assertEqual(lines[0], '[1] list for several: Some ("a", "b" of: a | b | c d)')
        self.assertEqual(lines[1:3], ["[2] list for several: None (none of: a)", '[3] list: One ("a" of: a | b)'])
        self.assertIn('"C19" … [5 picked more: browser_look with number 4] of: C0 | ', lines[3])
        none, gone = "that list has no such option", "there is no 99 on the page now: look again first"
        self.assertEqual(got["did"], ["a,b,c d", "b,c d", "b", "b", none, none, gone, "some,some,one,one", "Picked: none\na", "Picked: b | c d\na\nb\nc d"])

    def test_what_is_off_limits_in_a_list_is_never_picked(self):
        options = "<option>a</option><option disabled>b</option><optgroup disabled label=G><option>c</option></optgroup><option disabled>d</option><option>d</option>"
        got = look(
            f"""<select aria-label=One>{options}</select><select aria-label=Some multiple>{options}</select>
            <select aria-label=Shut disabled>{options}</select><fieldset disabled><select aria-label=Set>{options}</select></fieldset>""",
            """(() => {
              const news = [];
              for (const kind of ['input', 'change']) document.addEventListener(kind, () => news.push(kind));
              const pick = (n, option) => choose(n, option).why ?? all[n - 1].selectedIndex;
              return [pick(1, 'b'), pick(1, 'c'), pick(2, 'b'), pick(2, 'c'), pick(3, 'd'), pick(4, 'd'), news.length, all.slice(0, 4).map((e) => e.selectedIndex).join(), pick(1, 'd')];
            })()""",
        )
        option, shut = "that option is off limits now", "that list is off limits now"
        self.assertEqual(got["did"], [option] * 4 + [shut] * 2 + [0, "0,-1,0,0", 4])
        self.assertEqual([line.endswith(", off limits)") for line in got["text"].splitlines()], [False, False, True, True])

    def test_what_is_cut_says_so_and_can_be_read_whole(self):
        many = "".join(f"<option>C{i}</option>" for i in range(40))
        got = look(
            f"""<select aria-label=Many>{many}</select><div contenteditable aria-label=Draft>{"word " * 100}<a href="/x">Link</a> END</div>
            <textarea aria-label=Note>one\n{"two " * 100}</textarea><button>{"long " * 100}</button>
            <input type=password aria-label=Key value=secret><select aria-label=Few><option>A</option></select>""",
            "all.map(all.whole)",
        )
        lines = got["text"].splitlines()
        shown = " | ".join(f"C{i}" for i in range(20))
        self.assertEqual(lines[0], f'[1] list: Many ("C0" of: {shown} … [20 options more: browser_look with number 1])')
        self.assertRegex(lines[1], r"^\[2\] text box, with more in it: Draft \(\"word .*… \[\d+ letters more: browser_look with number 2\]\"\)$")
        self.assertIn("[3] link: Link", lines)
        self.assertRegex(lines[-4], r"^\[4\] text box: Note .*letters more: browser_look with number 4\]")
        self.assertRegex(lines[-3], r"^\[5\] button: long .*… \[299 letters more: browser_look with number 5\]$")
        self.assertEqual(lines[-2:], ["[6] text box: Key (filled in, hidden)", '[7] list: Few ("A" of: A)'])
        whole = got["did"]
        self.assertEqual(whole[0].split("\n"), [f"C{i}" for i in range(40)])
        self.assertRegex(whole[1], r"(?s)^(word\s){100}Link\sEND\s*$")
        self.assertEqual(whole[3], "one\n" + "two " * 100)
        self.assertEqual(whole[4], ("long " * 100).strip())
        self.assertNotIn("secret", json.dumps(got))

    def test_boxes_that_take_no_typed_text_are_set_or_say_why_not(self):
        got = look(
            """<body onchange="news.push(event.target.id)"><script>const news = []</script>
            <input id=date type=date><input id=time type=time value=09:00><input id=range type=range max=10><input id=color type=color>
            <input id=num type=number value=1><input id=text><input id=shut disabled><input id=tick type=checkbox><select id=list></select>
            <button id=other>Other</button>""",
            """(() => {
              const put = (n, text, replace = true) => fill(text, replace, n, false).why ?? all[n - 1].value;
              const did = [put(1, '2026-12-26'), put(1, '26/12/2026'), put(2, '10:30'), put(2, 'soon'), put(3, '7'), put(3, '70'),
                put(4, '#FF8800'), put(4, 'nice'), put(5, '2', false), put(5, 'abc'), put(1, ''), put(7, 'x'), put(8, 'x'), put(9, 'x')];
              const typed = [fill('x', true, 6), fill('x', true, 10), fill('x', true, 99)];
              const at = (e) => { e ? e.focus() : document.activeElement.blur(); return fill('5', true, null); };
              return { did, typed, cursor: [at(text), at(num), at(other), at(null)], news: news.join(' ') };
            })()""",
        )
        did, none = got["did"], {"set": False, "unless": "the cursor is in no text box: click one, or say its number"}
        other = "is no text box: if a click on it opens one, click it first, then type without a number"
        date, color = "that box takes a date, such as 2026-12-26", "that box takes a color, such as #ff8800"
        told = ["2026-12-26", date, "10:30", "that box takes a time, such as 10:30"]
        told += ["7", "that box takes a number from 0 to 10, in steps of 1", "#ff8800", color]
        told += ["12", "that box takes a number, such as 12.5", ""]
        told += ["that box can't be typed in now: a click on it may show another way", "that takes no text", "that is a list: use browser_choose"]
        self.assertEqual(did["did"], told)
        self.assertEqual(did["news"], "date time range color num date num", "the page hears of what took, and only that")
        self.assertEqual(did["typed"], [{"set": False}, {"why": f"10 {other}"}, {"why": "there is no 99 on the page now: look again first"}])
        self.assertEqual(did["cursor"], [{"set": False}, {"set": True}, none, none])
        for line in ("[1] date box: ", "[2] time box: ", "[3] slider: ", "[4] color box: ", "[5] number box: "):
            self.assertIn(line, got["text"])

    def test_scrolling_moves_what_is_in_the_middle_and_says_when_nothing_does(self):
        tall = "<div style='height:1500px'>Long</div>"
        inner = f"<style>body{{margin:0;overflow:hidden}}</style><div style='height:100vh;overflow:auto'>{tall}</div>"
        side = f"<style>body{{margin:0}}</style><div style='width:200px;height:400px;overflow:auto'>{tall}</div>"
        framed = f"<style>body{{margin:0}}</style><iframe id=f style='width:100%;height:90vh'></iframe><script>f.contentDocument.write(`{tall}`); f.contentDocument.close()</script>"
        shade = f"<my-plain><div style='height:100vh;overflow:auto'>{tall}</div></my-plain>"
        locked = f"<style>body{{overflow:hidden}}</style>{tall}"
        both = f"<div id=a style='height:300px;overflow:auto'>{tall}</div><div id=b style='height:300px;overflow:auto'>{tall}</div>"
        down_and_up = "[scroll(false, null), scroll(false, null), scroll(false, null), scroll(false, null), scroll(true, null)]"
        pointed = "[scroll(false, [50, 50]).moved, a.scrollTop, b.scrollTop, scroll(false, [600, 790]).moved]"
        kinds = ((inner, True), (side, True), (framed, True), (shade, True), (tall, False))
        asked = [*((page, down_and_up) for page, _ in kinds), (locked, "scroll(false, null)"), (both, pointed)]
        with concurrent.futures.ThreadPoolExecutor(4) as pool:
            *moves, shut, apart = (got["did"] for got in pool.map(lambda a: look(*a), asked))
        for (page, part), did in zip(kinds, moves):
            self.assertGreater(did[0]["moved"], 200, page)
            self.assertEqual(did[0]["part"], part, page)
            self.assertLess(did[-1]["moved"], -200, page)
        self.assertEqual(shut, {"moved": 0})
        self.assertEqual(apart, [240, 240, 0, 0], "only the part that was pointed at")


unittest.main(warnings="ignore")
