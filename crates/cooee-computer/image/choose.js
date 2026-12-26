// Picks an option of the list with `number`. In a list for several, adds it to what is picked, or takes it out again.
// Says that it is `done`, or `why` it can't be.
(number, option) => {
  const clean = (s) => s.replace(/\s+/g, ' ').trim();
  const e = globalThis.cooee?.[number - 1];
  if (!e?.isConnected) return { why: `there is no ${number} on the page now: look again first` };
  const named = e.localName === 'select' ? [...e.options].filter((o) => clean(o.text) === clean(option)) : [];
  if (!named.length) return { why: 'that list has no such option' };
  if (e.matches(':disabled')) return { why: 'that list is off limits now' };
  const picked = named.find((o) => !o.disabled && !o.closest('optgroup')?.disabled);
  if (!picked) return { why: 'that option is off limits now' };
  if (e.multiple) picked.selected = !picked.selected;
  else e.selectedIndex = picked.index;
  for (const news of ['input', 'change']) e.dispatchEvent(new Event(news, { bubbles: true }));
  return { done: true };
}
