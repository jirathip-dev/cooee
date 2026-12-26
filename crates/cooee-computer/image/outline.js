// Says what is on a page in plain lines, with a number for everything that can be clicked or filled in.
// The numbers belong to this `look`: what the bot does next is meant for the page that has it.
(from, room, look) => {
  const found = (globalThis.cooee = Object.assign([], { look }));
  const lines = [];
  // What isn't text counts as none: a form or a page gives its own box named `title` in place of its title.
  const clean = (s) => typeof s === 'string' ? s.replace(/\s+/g, ' ').trim() : '';
  // An element with `display: contents` shows what is in it, but has no box, so the browser calls it unseen.
  const bare = (e) => getComputedStyle(e).display === 'contents';
  const seen = (e) => bare(e) ? getComputedStyle(e).visibility === 'visible' : e.checkVisibility({ opacityProperty: true, visibilityProperty: true });
  const shown = (n) => n.nodeType === 1 && !['script', 'style', 'noscript', 'template'].includes(n.localName) && seen(n);
  const breaks = (e) => e.localName === 'br' || !['inline', 'contents'].includes(getComputedStyle(e).display);
  // What shows inside `e`: a component's own parts, and in its slots what the page put there.
  const inside = (e) => {
    const put = e.localName === 'slot' ? e.assignedNodes({ flatten: true }) : [];
    return put.length ? put : [...(e.shadowRoot || e).childNodes];
  };
  const words = (n, { pictures = false, not = null } = {}) => {
    if (n.nodeType === 3) return n.data;
    if (n === not || !shown(n)) return '';
    if (pictures && n.localName === 'img') return ` ${n.alt} `;
    const said = inside(n).map((c) => words(c, { pictures, not })).join('');
    return breaks(n) ? ` ${said} ` : said;
  };
  // What a thing holds is told apart from its name.
  const editor = (e) => e.isContentEditable && !e.parentElement?.isContentEditable;
  const holds = (e) => ['select', 'textarea'].includes(e.localName) || editor(e);
  const press = (e) => e.localName === 'input' && ['submit', 'button', 'reset', 'image'].includes(e.type);
  const name = (e) =>
    clean(e.getAttribute('aria-label')) || clean([...(e.localName !== 'form' && e.labels || [])].map((l) => words(l, { not: e })).join(' ')) || clean(e.getAttribute('placeholder')) ||
    clean(holds(e) ? '' : words(e)) || clean(press(e) ? e.value || e.alt || { submit: 'Submit', reset: 'Reset' }[e.type] : '') || clean(e.getAttribute('title')) ||
    clean(holds(e) ? '' : words(e, { pictures: true })) || clean(e.getAttribute('name'));
  const usable = (e) => inside(e).some((n) => shown(n) && (kind(n) || usable(n)));
  // The boxes `n` shows in: one for each line of a link that wraps. When it has none of its own, those of what is in it.
  const boxes = (n) => {
    let own = [];
    if (n.nodeType === 3) { const all = document.createRange(); all.selectNodeContents(n); own = all.getClientRects(); }
    else if (n.nodeType === 1 && !bare(n)) own = n.getClientRects();
    own = [...own].filter((b) => b.width && b.height);
    return own.length || n.nodeType !== 1 ? own : inside(n).filter((c) => c.nodeType === 3 || shown(c)).flatMap(boxes);
  };
  const outside = (all) => !all.length ? '' : all.every((b) => b.bottom < 0) ? ', above' : all.every((b) => b.top > innerHeight) ? ', below' : '';
  const solid = (n) => n.nodeType !== 1 ? null : !bare(n) ? n : inside(n).map(solid).find(Boolean);
  const up = (n) => n.assignedSlot || n.parentElement || n.getRootNode().host;
  // The innermost thing at a point.
  const hit = (x, y) => {
    let n = document.elementFromPoint(x, y);
    for (let deep; (deep = n?.shadowRoot?.elementFromPoint(x, y)) && deep !== n;) n = deep;
    return n;
  };
  // Whose click it is at a point: that of `e` itself or a label of it, of a label in it, of something usable in it, or of something else.
  const whose = (e, x, y) => {
    let n = hit(x, y), over = 'own';
    for (; n && n !== e && !(n.localName === 'label' && n.control === e); n = up(n)) {
      if (kind(n) || n.localName === 'iframe') over = 'inner';
      else if (n.localName === 'label' && over === 'own') over = 'label';
    }
    return n ? over : 'other';
  };
  // Where to click `e`: the middle of its largest piece in view, or else another spot of it, but never one that is something else's.
  // A label in it, such as a button's words, will do; in an editor it is a thing of its own.
  // Without such a spot, says whether what is in it is in the way (`covered`), or what isn't (`under`).
  found.middle = (e) => {
    let near = solid(e) || e;
    while (near && bare(near)) near = up(near);
    near?.scrollIntoView({ block: 'center', behavior: 'instant' });
    const [first] = boxes(e);
    if (first && outside([first])) scrollBy({ top: first.top - innerHeight / 2, behavior: 'instant' });
    const pieces = boxes(e).map((b) => [Math.max(b.left, 0), Math.max(b.top, 0), Math.min(b.right, innerWidth), Math.min(b.bottom, innerHeight)])
      .filter(([left, top, right, end]) => right > left && end > top)
      .sort((a, b) => (b[2] - b[0]) * (b[3] - b[1]) - (a[2] - a[0]) * (a[3] - a[1])).slice(0, 20);
    const at = (across, down) => ([left, top, right, end]) => [Math.round(left + (right - left) * across), Math.round(top + (end - top) * down)];
    const parts = [0.5, 0.25, 0.75, 0.1, 0.9, 0.01, 0.99];
    const spots = [...pieces.map(at(0.5, 0.5)), ...pieces.flatMap((b) => parts.flatMap((v) => parts.map((h) => at(h, v)(b))))];
    const firsts = {};
    for (const spot of spots) {
      const who = whose(e, ...spot);
      if (who === 'own') return spot;
      firsts[who] ??= spot;
    }
    if (firsts.label && !editor(e)) return firsts.label;
    return firsts.inner || firsts.label ? 'covered' : 'under';
  };
  // Puts the cursor in a box, unless it can't be reached. No pointer comes: a page can make the box a button as soon as one does.
  found.enter = (e) => {
    const at = found.middle(e);
    if (at === 'under' || at === 'covered' && !editor(e)) return at;
    e.focus({ preventScroll: true });
    return 'in';
  };
  // Whether what was told as a box to fill in or tick is a button now.
  const filled = new WeakSet();
  found.turned = (e) => filled.has(e) && press(e);
  // Whether a click at a point is still for `e`, now that the pointer is there.
  found.still = (e, x, y) => !!e?.isConnected && !found.turned(e) && (whose(e, x, y) === 'own' || String(found.middle(e)) === String([x, y]));
  // What can be used at a point, or else what shows there.
  found.at = (x, y) => {
    const top = hit(x, y);
    let n = top;
    while (n && !kind(n)) n = up(n);
    return n || top;
  };
  // What the cursor is in, also inside a component or a page in the page.
  found.cursor = () => {
    const within = (e) => { try { return (e.shadowRoot || e.contentDocument)?.activeElement; } catch { return null; } };
    let e = document.activeElement;
    for (let next = e; next; next = within(e)) e = next;
    return e;
  };
  const ticks = { checkbox: 'tick box', menuitemcheckbox: 'tick box', radio: 'choice', menuitemradio: 'choice', switch: 'switch' };
  const kind = (e) => {
    const tag = e.localName, role = e.getAttribute('role');
    if (tag === 'select') return e.multiple ? 'list for several' : 'list';
    if (tag === 'textarea' || editor(e)) return 'text box';
    if (tag === 'input') return { checkbox: 'tick box', radio: 'choice', file: 'file box', range: 'slider', date: 'date box', time: 'time box', month: 'month box', week: 'week box', 'datetime-local': 'date and time box',
      color: 'color box', number: 'number box' }[e.type] ?? (press(e) ? 'button' : e.type === 'hidden' ? null : 'text box');
    if (ticks[role]) return ticks[role];
    if (tag === 'a' && e.href) return 'link';
    if (tag === 'button' || tag === 'summary' || ['button', 'tab', 'menuitem', 'option', 'treeitem'].includes(role)) return 'button';
    if (role === 'link' || role === 'combobox') return role;
    return e.hasAttribute('onclick') ? 'button' : null;
  };
  const cut = (said, number) => said.length > 200 ? `${said.slice(0, 200)}… ${rest(said.length - 200, 'letters', number)}` : said;
  const rest = (left, what, number) => `[${left} ${what} more: browser_look with number ${number}]`;
  const options = (e) => [...e.options].map((o) => clean(o.text));
  const picked = (e) => [...e.selectedOptions].map((o) => clean(o.text));
  // All of one thing: what is in a box, each option of a list, or its words.
  found.whole = (e) => {
    if (e.type === 'password') return state(e);
    if (e.localName === 'select') return [...(e.multiple ? [`Picked: ${picked(e).join(' | ') || 'none'}`] : []), ...options(e)].join('\n');
    if (['input', 'textarea'].includes(e.localName) && !press(e)) return e.value;
    if (editor(e)) return e.innerText;
    return [...new Set([name(e), clean(words(e))])].join('\n');
  };
  const list = (e, number) => {
    const some = (all, join, what) => `${all.slice(0, 20).join(join)}${all.length > 20 ? ` … ${rest(all.length - 20, what, number)}` : ''}`;
    const now = picked(e).map((o) => `"${o}"`);
    return `${some(now, ', ', 'picked') || (e.multiple ? 'none' : '""')} of: ${some(options(e), ' | ', 'options')}`;
  };
  // What a thing made to work like a tick box, a button that stays in, or a tab says of itself.
  const says = (e) => {
    const on = { true: 'on', false: 'off', mixed: 'partly on' };
    const tick = ticks[e.getAttribute('role')] ? on[e.getAttribute('aria-checked')] || 'off' : on[e.getAttribute('aria-pressed')];
    return [tick, e.getAttribute('aria-selected') === 'true' && 'selected'].filter(Boolean);
  };
  const state = (e, number) => {
    const say = [];
    if (e.type === 'password') say.push(e.value ? 'filled in, hidden' : 'empty');
    else if (e.localName === 'select') say.push(list(e, number));
    else if (e.localName === 'input' && ['checkbox', 'radio'].includes(e.type)) say.push(e.checked ? 'on' : 'off');
    else if (['input', 'textarea'].includes(e.localName) && e.value && !press(e)) say.push(`"${cut(clean(e.value), number)}"`);
    else if (editor(e) && clean(words(e))) say.push(`"${cut(clean(words(e)), number)}"`);
    if (e.localName !== 'input') say.push(...says(e));
    if (Element.prototype.matches.call(e, ':disabled') || e.getAttribute('aria-disabled') === 'true') say.push('off limits');
    return say.length ? ` (${say.join(', ')})` : '';
  };
  let text = '';
  const flush = () => { if (clean(text)) lines.push(clean(text)); text = ''; };
  const walk = (node) => {
    if (node.nodeType === 3) { text += node.data; return; }
    if (!shown(node)) return;
    const what = kind(node);
    if (what) {
      flush();
      if (node.localName === 'input' && !press(node)) filled.add(node);
      const number = found.push(node), said = name(node), more = usable(node);
      const short = !more ? cut(said, number) : said.length > 80 ? `${said.slice(0, 80)}…` : said;
      lines.push(`[${number}] ${what}${outside(boxes(node))}${more ? ', with more in it' : ''}: ${short}${state(node, number)}`);
      if (!more) return;
      for (const child of inside(node)) walk(child);
      flush();
      return;
    }
    const block = breaks(node);
    if (block) flush();
    if (/^h[1-6]$/.test(node.localName)) { lines.push(`${'#'.repeat(+node.localName[1])} ${clean(words(node))}`); if (!usable(node)) return; }
    if (node.localName === 'img' && node.alt) { lines.push(`(picture: ${clean(node.alt)})`); return; }
    if (node.localName === 'iframe') {
      const b = node.getBoundingClientRect();
      lines.push(`(a page in the page, at ${Math.round(b.x)},${Math.round(b.y)}, ${Math.round(b.width)} by ${Math.round(b.height)}: click in it by position)`);
      return;
    }
    for (const child of inside(node)) walk(child);
    if (block) flush();
  };
  walk(document.body || document.documentElement); flush();
  const all = lines.join('\n');
  return { title: clean(document.title), url: location.href, text: all.slice(from, from + room), left: Math.max(0, all.length - from - room),
    y: Math.round(scrollY), high: Math.round(document.documentElement.scrollHeight), view: innerHeight };
}
