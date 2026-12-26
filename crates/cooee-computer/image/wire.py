"""Talks to the browser on its own port (the DevTools protocol)."""

import base64
import http.client
import json
import os
import socket
import struct
import time

PORT = 9222
WAIT = 30
UNSEEN = (
    "The page doesn't answer. If the picture shows a question box, use browser_answer first. "
    "If it shows none, look again in a moment, or leave the page: browser_open and browser_tab still work."
)
# What can take long while the page itself is fine.
APART = {"Page.navigate", "Page.captureScreenshot", "Page.handleJavaScriptDialog"}


class Trouble(Exception):
    """What to tell the bot when something didn't work."""


class Moved(Trouble):
    """The page went on to another one before it could answer."""


# What the browser says of a page that is no longer there.
GONE = ("Cannot find context", "Cannot find default execution context", "Execution context was destroyed", "Inspected target navigated", "No frame")


class Asked(Exception):
    """The page put up a question box, and does nothing else until it is answered."""

    def __init__(self, asked):
        super().__init__(self.told(asked) if asked else UNSEEN)
        self.about = asked

    def told(self, asked):
        filled = f' The answer "{asked["defaultPrompt"]}" is filled in.' if asked.get("defaultPrompt") else ""
        return f'The page asks ({asked["type"]}): "{asked["message"]}".{filled} Use browser_answer first.'


class Browser:
    def __init__(self, port=PORT):
        about = http.client.HTTPConnection("127.0.0.1", port, timeout=5)
        about.request("GET", "/json/version")
        path = json.loads(about.getresponse().read())["webSocketDebuggerUrl"].split(str(port), 1)[1]
        self.name = path.rsplit("/", 1)[-1]
        self.sock = socket.create_connection(("127.0.0.1", port), 30)
        key = base64.b64encode(os.urandom(16)).decode()
        self.sock.sendall(
            f"GET {path} HTTP/1.1\r\nHost: localhost\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"
            f"Sec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n\r\n".encode()
        )
        self.held = b""
        while b"\r\n\r\n" not in self.held:
            self.more()
        head, self.held = self.held.split(b"\r\n\r\n", 1)
        if b" 101 " not in head.split(b"\r\n")[0]:
            raise Trouble("the browser didn't answer")
        self.count = 0
        self.questions = {}
        self.late = {}

    def alive(self):
        """Whether the browser is still there. Asked before it is to do something, so that nothing is done twice."""
        try:
            self.call("Browser.getVersion", wait=5)
        except OSError:
            return False
        except Trouble:
            pass
        return True

    def enable(self, session, wait):
        """Asks for a tab's news."""
        try:
            self.call("Page.enable", session, wait)
        except Asked:
            pass

    def write(self, data):
        size, mask = len(data), os.urandom(4)
        if size < 126:
            head = struct.pack("!BB", 0x81, 0x80 | size)
        elif size < 1 << 16:
            head = struct.pack("!BBH", 0x81, 0x80 | 126, size)
        else:
            head = struct.pack("!BBQ", 0x81, 0x80 | 127, size)
        wide = (mask * (size // 4 + 1))[:size]
        hidden = (int.from_bytes(data, "big") ^ int.from_bytes(wide, "big")).to_bytes(size, "big")
        self.sock.sendall(head + mask + hidden)

    def more(self):
        got = self.sock.recv(1 << 16)
        if not got:
            raise OSError("the browser closed")
        self.held += got

    def frame(self):
        """The next piece; what has come of it stays held when the wait runs out."""
        self.hold(2)
        size, start = self.held[1] & 127, 2
        if size > 125:
            start = 4 if size == 126 else 10
            self.hold(start)
            size = int.from_bytes(self.held[2:start], "big")
        self.hold(start + size)
        first, piece = self.held[0], self.held[start : start + size]
        self.held = self.held[start + size :]
        return first, piece

    def hold(self, size):
        while len(self.held) < size:
            self.more()

    def read(self):
        whole = b""
        while True:
            first, piece = self.frame()
            if first & 15 == 8:
                raise OSError("the browser closed")
            if first & 15 < 3:
                whole += piece
                if first & 128:
                    return json.loads(whole)

    def call(self, method, session=None, wait=None, **params):
        """Has the browser, or the tab of `session`, do something. A tab that doesn't answer may show a box this
        connection didn't see open, or be stuck: it counts as one that asks something unknown until it does."""
        if session in self.questions and method != "Page.handleJavaScriptDialog":
            raise Asked(self.questions[session])
        self.count += 1
        id = self.count
        message = {"id": id, "method": method, "params": params}
        if session:
            message["sessionId"] = session
        self.write(json.dumps(message).encode())
        until = time.monotonic() + (wait or WAIT)
        while time.monotonic() < until:
            self.sock.settimeout(max(0.1, until - time.monotonic()))
            try:
                said = self.read()
            except TimeoutError:
                break
            if said.get("id") == id:
                if "error" in said:
                    why = said["error"].get("message", "the browser refused")
                    raise Moved("the page moved on: look again first") if why.startswith(GONE) else Trouble(why)
                return said["result"]
            if said.get("id") in self.late:
                where = self.late.pop(said["id"])
                if self.questions.get(where) == {}:
                    del self.questions[where]
            about, where = said.get("method"), said.get("sessionId")
            if about == "Page.javascriptDialogOpening":
                self.questions[where] = said["params"]
                if where == session:
                    raise Asked(said["params"])
            elif about == "Page.javascriptDialogClosed":
                self.questions.pop(where, None)
        if session and method not in APART:
            self.late[id] = session
            raise Asked(self.questions.setdefault(session, {}))
        raise Trouble("the page is too slow to answer: look again in a moment")
