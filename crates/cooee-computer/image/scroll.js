// Scrolls by most of a screen what is at the place `at`, or in the middle: the innermost part there that can still move.
// Says how far it `moved`, and whether that was only a `part` of the page; or where to turn the `wheel`, over a page of another site.
(up, at) => {
  const style = (n) => n.ownerDocument.defaultView.getComputedStyle(n).overflowY;
  const above = (n) => n.assignedSlot || n.parentElement || n.getRootNode().host || n.ownerDocument.defaultView.frameElement;
  const can = (n) => {
    if (n.scrollHeight <= n.clientHeight + 1) return false;
    const { documentElement: root, body, scrollingElement } = n.ownerDocument;
    if (n !== scrollingElement) return ['auto', 'scroll', 'overlay'].includes(style(n));
    const whole = body && style(root) === 'visible' ? body : root;
    return !['hidden', 'clip'].includes(style(whole));
  };
  const by = (n) => Math.min(n.clientHeight, innerHeight) * (up ? -0.8 : 0.8);
  const pull = (n) => {
    const was = n.scrollTop;
    n.scrollBy({ top: by(n), behavior: 'instant' });
    return Math.round(n.scrollTop - was);
  };
  const [x, y] = at || [innerWidth / 2, innerHeight / 2];
  let n = null;
  for (let from = document, left = x, top = y; from;) {
    const next = from.elementFromPoint(left, top);
    if (!next || next === n) break;
    n = next; from = n.shadowRoot;
    if (n.localName !== 'iframe') continue;
    try { from = n.contentDocument; } catch { from = null; }
    if (!from) return { wheel: [x, y, by(n)] };
    const b = n.getBoundingClientRect();
    left -= b.x + n.clientLeft; top -= b.y + n.clientTop;
  }
  let parts = [];
  for (n = n || document.scrollingElement; n; n = above(n)) if (can(n)) parts.push(n);
  if (!parts.length && !at) {
    // Nothing in the middle scrolls: the largest part that does.
    const room = (e) => {
      const b = e.getBoundingClientRect();
      return Math.max(0, Math.min(b.right, innerWidth) - Math.max(b.left, 0)) * Math.max(0, Math.min(b.bottom, innerHeight) - Math.max(b.top, 0));
    };
    const all = (from) => [...from.querySelectorAll('*')].flatMap((e) => e.shadowRoot ? [e, ...all(e.shadowRoot)] : [e]);
    parts = all(document).filter((e) => can(e) && e.checkVisibility() && room(e)).sort((a, b) => room(b) - room(a)).slice(0, 1);
  }
  for (const part of parts) {
    const moved = pull(part);
    if (moved) return { moved, part: part !== document.scrollingElement };
  }
  return { moved: 0 };
}
