import { type RefObject, useEffect, useState } from 'react';

/** What a scroll within this many pixels of the first or last line hides is not worth a sign. */
const SIGN_SLOP = 2;

/** Whether a list that scrolls has more above and below what shows. */
export function useHidden(listRef: RefObject<HTMLElement | null>): { readonly above: boolean; readonly below: boolean } {
  const [above, setAbove] = useState(false);
  const [below, setBelow] = useState(false);
  useEffect(() => {
    const list = listRef.current;
    if (list === null) {
      return;
    }
    const look = () => {
      setAbove(list.scrollTop > SIGN_SLOP);
      setBelow(list.scrollHeight - list.clientHeight - list.scrollTop > SIGN_SLOP);
    };
    // It calls once at the start, and again when the timers make the Panel narrower or the content grows or shrinks.
    const observer = new ResizeObserver(look);
    for (const each of [list, ...list.children]) {
      observer.observe(each);
    }
    list.addEventListener('scroll', look, { passive: true });
    return () => {
      observer.disconnect();
      list.removeEventListener('scroll', look);
    };
    // After every render: another one may have brought other children.
  });
  return { above, below };
}
