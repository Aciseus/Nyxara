import { useCallback, useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import { shell } from '../lib/shell';

/* Lists of any length: only the rows that can be seen are in the page, and empty space stands for the others. */

/* Rows above and below that are ready before they are seen, and the steps in which the first and the last one move. */
const SPARE = 10,
  STEP = 8;

interface List {
  count: number;
  /* What a row measures, in pixels. All of them have to be as high. */
  height: number;
  draw: (at: number) => ReactNode;
  /* Asks for more rows, once the last one can almost be seen. */
  more?: (() => void) | null;
}

function useShown(count: number, height: number, more: List['more']) {
  const box = useRef<any>(null),
    asked = useRef(-1),
    ask = useRef(more);
  ask.current = more;
  const [shown, show] = useState([0, 6 * STEP]);
  const look = useCallback(() => {
    const el = box.current,
      frame = el && el.closest('.sc');
    if (!frame) return;
    const list = el.getBoundingClientRect(),
      view = frame.getBoundingClientRect(),
      row = height * (view.height / frame.offsetHeight || 1), // the window can be zoomed
      from = Math.floor((view.top - list.top) / row) - SPARE,
      to = Math.ceil((view.bottom - list.top) / row) + SPARE;
    const next = [Math.min(count, Math.max(0, Math.floor(from / STEP) * STEP)), Math.max(0, Math.min(count, Math.ceil(to / STEP) * STEP))];
    show((was) => (was[0] === next[0] && was[1] === next[1] ? was : next));
    // a list that is folded has no height, and wants nothing
    if (ask.current && next[1] >= count && list.height > 0 && asked.current !== count) {
      asked.current = count;
      ask.current();
    }
  }, [count, height]);
  useLayoutEffect(() => {
    const frame = box.current && box.current.closest('.sc');
    if (!frame) return;
    const size = new ResizeObserver(look);
    size.observe(frame);
    size.observe(box.current);
    frame.addEventListener('scroll', look, { passive: true });
    return () => {
      size.disconnect();
      frame.removeEventListener('scroll', look);
    };
  }, [look]);
  useLayoutEffect(look);
  // rows that come into view by scrolling are new to the page, so nobody else puts them into the chosen language
  useLayoutEffect(() => {
    const app = shell.current;
    if (app && app.tongue && box.current) app.tongue(box.current);
  }, [shown]);
  const from = Math.min(shown[0], count),
    to = Math.max(from, Math.min(shown[1], count));
  return { box, from, to };
}

const each = (from: number, to: number, draw: List['draw']) => Array.from({ length: to - from }, (_, at) => draw(from + at));

/* Rows below each other. */
export function Rows({ count, height, draw, more }: List) {
  const { box, from, to } = useShown(count, height, more);
  return (
    <div ref={box} style={{ height: count * height, position: 'relative' }}>
      <div style={{ position: 'absolute', top: from * height, left: 0, right: 0 }}>{each(from, to, draw)}</div>
    </div>
  );
}

/* The rows of a table. */
export function TableRows({ count, height, draw, more, columns }: List & { columns: number }) {
  const { box, from, to } = useShown(count, height, more);
  const gap = (rows: number, key: string) =>
    rows > 0 && (
      <tr key={key} aria-hidden="true" className="gap">
        <td colSpan={columns} style={{ height: rows * height, padding: 0 }} />
      </tr>
    );
  return (
    <tbody ref={box}>
      {gap(from, 'above')}
      {each(from, to, draw)}
      {gap(count - to, 'below')}
    </tbody>
  );
}
