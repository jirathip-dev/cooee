"""The owner's pointer and keys on the display. What is there is looked at and used in one go: meanwhile the display does
nothing for any other program, so no window of another bot can come under a click or get a key in between."""

import contextlib
import ctypes
from collections import namedtuple
from ctypes import byref, c_char_p, c_int, c_long, c_uint, c_ulong, c_void_p

from places import HIGH, WIDE
from wire import Trouble

SHOWN, MANAGED, TRANSIENT, PING = 2, b"WM_STATE", b"WM_TRANSIENT_FOR", b"_NET_WM_PING"
# A window on the display and where it is. `own` is the program's window inside its frame; a menu or a tip has none.
Shown = namedtuple("Shown", "window own xs ys")
# What the display tells as it happens, by its numbers. How a window lost the keys: for good, or only while a menu is open.
LOST, MADE, WENT, CAME, MOVED, SAID = 10, 16, 18, 19, 22, 33
FOR_GOOD, INSIDE = (0, 3), 2
WINDOWS, KEYS_OF = 1 << 19, 1 << 21
# The same number for all windows of one program.
PROGRAM = 21


class Attributes(ctypes.Structure):
    """XWindowAttributes."""

    _fields_ = [
        *((name, c_int) for name in ("x", "y", "width", "height", "border", "depth")),
        ("visual", c_void_p),
        ("root", c_ulong),
        *((name, c_int) for name in ("kind", "bit_gravity", "win_gravity", "backing_store")),
        *((name, c_ulong) for name in ("backing_planes", "backing_pixel")),
        ("save_under", c_int),
        ("colormap", c_ulong),
        *((name, c_int) for name in ("map_installed", "map_state")),
        *((name, c_long) for name in ("all_events", "your_events", "no_propagate")),
        ("override_redirect", c_int),
        ("screen", c_void_p),
    ]


class Image(ctypes.Structure):
    """The start of an XImage."""

    _fields_ = [
        *((name, c_int) for name in ("width", "height", "xoffset", "format")),
        ("data", c_void_p),
        *((name, c_int) for name in ("byte_order", "unit", "bit_order", "pad", "depth", "line", "bits")),
    ]


class Said(ctypes.Structure):
    """XClientMessageEvent."""

    _fields_ = [("kind", c_int), ("serial", c_ulong), ("sent", c_int), ("display", c_void_p), ("window", c_ulong), ("about", c_ulong), ("format", c_int), ("data", c_long * 5)]


class Lost(ctypes.Structure):
    """XFocusChangeEvent."""

    _fields_ = [("kind", c_int), ("serial", c_ulong), ("sent", c_int), ("display", c_void_p), ("window", c_ulong), ("mode", c_int), ("detail", c_int)]


class Changed(ctypes.Structure):
    """The start of what the display tells of a window in another one: where it is only when it was made or moved."""

    _fields_ = [("kind", c_int), ("serial", c_ulong), ("sent", c_int), ("display", c_void_p), ("parent", c_ulong), ("window", c_ulong), *((name, c_int) for name in ("x", "y", "width", "height"))]


class Event(ctypes.Union):
    """XEvent."""

    _fields_ = [("kind", c_int), ("said", Said), ("lost", Lost), ("changed", Changed), ("room", c_long * 24)]


# What one program asks wrongly, such as of a window that has just closed, must not end this one.
WRONG = ctypes.CFUNCTYPE(c_int, c_void_p, c_void_p)(lambda *_: 0)


def library(name, **does):
    """A library with, for each of its functions in use, what it gives and takes."""
    found = ctypes.CDLL(name)
    for function, (gives, *takes) in does.items():
        getattr(found, function).restype, getattr(found, function).argtypes = gives, takes
    return found


class Display:
    def __init__(self, name=":1"):
        windows = ctypes.POINTER(c_ulong)
        self.x = library(
            "libX11.so.6",
            XOpenDisplay=(c_void_p, c_char_p),
            XDefaultRootWindow=(c_ulong, c_void_p),
            XGrabServer=(c_int, c_void_p),
            XUngrabServer=(c_int, c_void_p),
            XSync=(c_int, c_void_p, c_int),
            XFree=(c_int, c_void_p),
            XInternAtom=(c_ulong, c_void_p, c_char_p, c_int),
            XQueryTree=(c_int, c_void_p, c_ulong, windows, windows, ctypes.POINTER(windows), ctypes.POINTER(c_uint)),
            XGetWindowAttributes=(c_int, c_void_p, c_ulong, ctypes.POINTER(Attributes)),
            XGetWindowProperty=(c_int, c_void_p, c_ulong, c_ulong, c_long, c_long, c_int, c_ulong, windows, ctypes.POINTER(c_int), windows, windows, ctypes.POINTER(windows)),
            XGrabPointer=(c_int, c_void_p, c_ulong, c_int, c_uint, c_int, c_int, c_ulong, c_ulong, c_ulong),
            XUngrabPointer=(c_int, c_void_p, c_ulong),
            XSetSelectionOwner=(c_int, c_void_p, c_ulong, c_ulong, c_ulong),
            XCloseDisplay=(c_int, c_void_p),
            XSetErrorHandler=(c_void_p, c_void_p),
            XSelectInput=(c_int, c_void_p, c_ulong, c_long),
            XPending=(c_int, c_void_p),
            XNextEvent=(c_int, c_void_p, ctypes.POINTER(Event)),
            XSendEvent=(c_int, c_void_p, c_ulong, c_int, c_long, ctypes.POINTER(Event)),
            XTranslateCoordinates=(c_int, c_void_p, c_ulong, c_ulong, c_int, c_int, ctypes.POINTER(c_int), ctypes.POINTER(c_int), windows),
            XGetInputFocus=(c_int, c_void_p, windows, ctypes.POINTER(c_int)),
            XSetInputFocus=(c_int, c_void_p, c_ulong, c_int, c_ulong),
            XStringToKeysym=(c_ulong, c_char_p),
            XKeysymToKeycode=(ctypes.c_ubyte, c_void_p, c_ulong),
            XGetImage=(ctypes.POINTER(Image), c_void_p, c_ulong, c_int, c_int, c_uint, c_uint, c_ulong, c_int),
            XkbKeycodeToKeysym=(c_ulong, c_void_p, ctypes.c_ubyte, c_int, c_int),
        )
        self.test = library(
            "libXtst.so.6",
            XTestFakeMotionEvent=(c_int, c_void_p, c_int, c_int, c_int, c_ulong),
            XTestFakeButtonEvent=(c_int, c_void_p, c_uint, c_int, c_ulong),
            XTestFakeKeyEvent=(c_int, c_void_p, c_uint, c_int, c_ulong),
        )
        self.here = self.x.XOpenDisplay(name.encode())
        if not self.here:
            raise Trouble("the display is off")
        self.root = self.x.XDefaultRootWindow(self.here)
        self.x.XSetErrorHandler(WRONG)

    def close(self):
        self.x.XCloseDisplay(self.here)

    @contextlib.contextmanager
    def alone(self):
        """Nothing changes on the display meanwhile but by this."""
        self.x.XGrabServer(self.here)
        try:
            yield
        finally:
            self.x.XUngrabServer(self.here)
            self.sync()

    def sync(self):
        """Waits until the display has done all of it."""
        self.x.XSync(self.here, 0)

    def around(self, window):
        """What `window` is in, and what is in it, the topmost last."""
        root, parent, inside, many = c_ulong(), c_ulong(), ctypes.POINTER(c_ulong)(), c_uint()
        if not self.x.XQueryTree(self.here, window, root, parent, inside, many):
            return 0, []
        found = inside[: many.value]
        if inside:
            self.x.XFree(inside)
        return parent.value, found

    def named(self, name):
        """The display's number for a name."""
        return self.x.XInternAtom(self.here, name, 0)

    def property(self, window, name):
        """The first number of a window's property, or 0."""
        kind, size, many, more, value = c_ulong(), c_int(), c_ulong(), c_ulong(), ctypes.POINTER(c_ulong)()
        self.x.XGetWindowProperty(self.here, window, self.named(name), 0, 1, 0, 0, kind, size, many, more, value)
        first = value[0] if value and many.value else 0
        if value:
            self.x.XFree(value)
        return first

    def shown(self):
        """The windows that show, the topmost first. Programs keep some just outside the display, which nobody sees."""
        found = []
        for window in reversed(self.around(self.root)[1]):
            a = Attributes()
            self.x.XGetWindowAttributes(self.here, window, a)
            if a.map_state == SHOWN and a.x + a.width > 0 and a.y + a.height > 0:
                found.append(Shown(window, self.own(window), range(a.x, a.x + a.width), range(a.y, a.y + a.height)))
        return found

    def picture(self, top):
        """The pixels of the place that starts at `top`, 4 bytes for each. What lay over a window is never left on it: the
        display wipes it there at once, before the program paints."""
        image = self.x.XGetImage(self.here, self.root, 0, top, WIDE, HIGH, 0xFFFFFF, 2)
        if not image:
            raise Trouble("the display gives no picture")
        pixels = ctypes.string_at(image.contents.data, image.contents.line * HIGH)
        self.x.XFree(image.contents.data)
        self.x.XFree(image)
        return pixels

    def own(self, window):
        """The program's window in a frame of the window manager, or 0."""
        near = [window]
        for one in near:
            if self.property(one, MANAGED):
                return one
            near += self.around(one)[1]
        return 0

    def parent(self, own):
        """The window that a question box belongs to, or 0."""
        return self.property(own, TRANSIENT)

    def lists(self, window):
        """Whether it is a menu or a list to pick from."""
        return self.property(window, b"_NET_WM_WINDOW_TYPE") == self.named(b"_NET_WM_WINDOW_TYPE_MENU")

    def spot(self, own):
        """Where a program's window starts."""
        x, y, inside = c_int(), c_int(), c_ulong()
        self.x.XTranslateCoordinates(self.here, own, self.root, 0, 0, x, y, inside)
        return x.value, y.value

    def listen(self, own=None):
        """From now on `happened` tells what comes, goes and moves on the display, or that `own` lost the keys."""
        self.x.XSelectInput(self.here, own or self.root, KEYS_OF if own else WINDOWS)

    def happened(self):
        """What happened since the last time, in the order it did: what it was, the window, and where that is or the number."""
        self.sync()
        told, event = [], Event()
        while self.x.XPending(self.here):
            self.x.XNextEvent(self.here, byref(event))
            kind, changed = event.kind, event.changed
            if kind == LOST and event.lost.mode in FOR_GOOD and event.lost.detail != INSIDE:
                told.append((LOST, event.lost.window, None))
            elif kind in (MADE, MOVED):
                told.append((MOVED, changed.window, range(changed.y, changed.y + changed.height)))
            elif kind in (CAME, WENT):
                told.append((kind, changed.window, None))
            elif kind == SAID and event.said.data[0] == self.named(PING):
                told.append((SAID, event.said.data[2], event.said.data[1]))
        return told

    def ask(self, own, number):
        """Has a program say `number` once it has done all that came to its window before this."""
        event = Event(said=Said(kind=SAID, window=own, about=self.named(b"WM_PROTOCOLS"), format=32, data=(self.named(PING), number, own, 0, 0)))
        self.x.XSendEvent(self.here, own, 0, 0, event)

    def focus(self):
        """The window that gets the keys, or 0."""
        now, back = c_ulong(), c_int()
        self.x.XGetInputFocus(self.here, now, back)
        window = now.value
        while window > 1:
            parent, _ = self.around(window)
            if parent == self.root:
                return window
            window = parent
        return 0

    def grabbed(self):
        """Whether a program gets every click now, wherever it is: a menu does that while it is open."""
        if self.x.XGrabPointer(self.here, self.root, 0, 0, 1, 1, 0, 0, 0):
            return True
        self.x.XUngrabPointer(self.here, 0)
        return False

    def give(self, own):
        """Lets a program's window have the keys, as if it came back from another one: that closes every open menu."""
        self.x.XSetInputFocus(self.here, self.root, 1, 0)
        self.x.XSetInputFocus(self.here, own, 1, 0)

    def forget(self):
        """Empties the clipboard: from now on it is no program's. The browser drops what it had there, and isn't asked."""
        for kind in (b"CLIPBOARD", b"PRIMARY"):
            self.x.XSetSelectionOwner(self.here, self.named(kind), 0, 0)
        self.sync()

    def move(self, x, y):
        self.test.XTestFakeMotionEvent(self.here, -1, x, y, 0)

    def button(self, number, down):
        self.test.XTestFakeButtonEvent(self.here, number, down, 0)

    def key(self, name):
        return self.x.XKeysymToKeycode(self.here, self.x.XStringToKeysym(name.encode()))

    def letters(self):
        """The keys to press for each letter the keyboard has."""
        found = {}
        for level, held in ((1, [self.key("Shift_L")]), (0, [])):
            for code in range(8, 256):
                letter = self.x.XkbKeycodeToKeysym(self.here, code, 0, level)
                if 32 <= letter < 127:
                    found[chr(letter)] = [*held, code]
        return {**found, "\n": [self.key("Return")], "\t": [self.key("Tab")]}

    def press(self, codes):
        """Presses keys, each while the ones before it are down."""
        for code in codes:
            self.test.XTestFakeKeyEvent(self.here, code, 1, 0)
        for code in reversed(codes):
            self.test.XTestFakeKeyEvent(self.here, code, 0, 0)
