// Sets a box that takes no typed text, such as a date: the one with `number`, or else the one the cursor is in.
// Says whether it is `set`, or is to be typed in instead, or `why` neither can be. What seems to be no text box may hide one from
// scripts: it is to be typed in only if it does, and `unless` says why not otherwise. Once it is `entered`, the cursor must be in it.
// Leaves `cooee.took`, which says later whether the box holds what was meant: a page can cut the text, change it or turn it down.
(text, replace, number, entered) => {
  const shapes = {
    date: 'a date, such as 2026-12-26', time: 'a time, such as 10:30', 'datetime-local': 'a date and time, such as 2026-12-26T10:30',
    month: 'a month, such as 2026-12', week: 'a week, such as 2026-W52', color: 'a color, such as #ff8800', number: 'a number, such as 12.5',
  };
  const numbered = number !== null, cooee = globalThis.cooee;
  const e = numbered ? cooee?.[number - 1] : cooee?.cursor();
  if (numbered && !e?.isConnected) return { why: `there is no ${number} on the page now: look again first` };
  if (entered && cooee.cursor() !== e) return { why: `going into ${number} put the cursor elsewhere, so nothing was typed: look where it is, and type without a number if that is right` };
  cooee.into = e;
  const tag = e?.localName, box = tag === 'input' || tag === 'textarea';
  // An editor tells its lines and spaces in its own way: those that follow each other count as one.
  const plain = (s) => {
    const lines = s.replace(/\r\n?/g, '\n');
    return box ? lines : lines.replace(/[\u200b\ufeff]/g, '').replace(/\s*\n\s*/g, '\n').replace(/[^\S\n]+/g, ' ').trim();
  };
  const held = () => plain((box ? e.value : e?.innerText) ?? '');
  // What was there before the cursor came, for a page can change it then, and what the thing is, for it can become a button.
  const old = entered ? cooee.before : held(), more = plain(text), kind = () => box ? e.type : e?.isContentEditable, was = kind();
  cooee.before = old;
  // Whether all of the old text is there still, with the new at `at`. An editor may drop or add a space where they meet, but not
  // drop one that was given.
  const fits = (now, at) => {
    if (box) return now.startsWith(more, at) && now.slice(at + more.length) === old.slice(at);
    const head = old.slice(0, at).trimEnd(), tail = old.slice(at).trimStart();
    const past = (i) => /\s/.test(now[i] ?? '') ? i + 1 : i;
    const from = past(head.length), to = from + more.length, rest = past(to);
    const cut = head && /^\s/.test(text) && from === head.length || tail && /\s$/.test(text) && rest === to;
    return !cut && now.startsWith(more, from) && now.slice(rest) === tail;
  };
  // Where the new text goes, or null if no script can tell.
  const spot = numbered ? old.length : box ? e.selectionEnd : null;
  const added = (now) => {
    if (spot !== null) return now.startsWith(old.slice(0, spot)) && fits(now, spot);
    for (let at = 0; at <= old.length; at++) {
      if (fits(now, at)) return true;
      if (now[at] !== old[at]) return false;
    }
    return false;
  };
  cooee.took = () => kind() === was && (replace ? held() === more : added(held()));
  if (tag === 'select') return { why: 'that is a list: use browser_choose' };
  if (!box) {
    if (e?.editContext || e?.isContentEditable && !e.parentElement?.isContentEditable) return { set: false };
    if (numbered) return { why: `${number} is no text box: if a click on it opens one, click it first, then type without a number` };
    return e?.ownerDocument.designMode === 'on' ? { set: false } : { set: false, unless: 'the cursor is in no text box: click one, or say its number' };
  }
  if (['checkbox', 'radio', 'file', 'submit', 'button', 'reset', 'image'].includes(e.type)) return { why: 'that takes no text' };
  if (e.matches(':disabled') || e.readOnly) return { why: "that box can't be typed in now: a click on it may show another way" };
  const slider = e.type === 'range';
  const shape = slider ? `a number from ${e.min || 0} to ${e.max || 100}, in steps of ${e.step || 1}` : shapes[e.type];
  if (!shape) return { set: false };
  const first = e.value, want = (replace || e.type !== 'number' ? '' : first) + text.trim();
  e.value = want;
  const same = slider ? want !== '' && Math.abs(e.value - want) < 1e-9 : e.type === 'color' ? e.value === want.toLowerCase() : !e.value === !want;
  if (!same) { e.value = first; return { why: `that box takes ${shape}` }; }
  const set = e.value;
  cooee.took = () => kind() === was && e.value === set;
  e.focus();
  for (const news of ['input', 'change']) e.dispatchEvent(new Event(news, { bubbles: true, composed: news === 'input' }));
  return { set: true };
}
