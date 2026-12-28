export const plural = (n?: any, w?: any) => n.toLocaleString('en') + ' ' + w + (n === 1 ? '' : 's');
export const bytes = (v?: any) => {
  let i = 0;
  while (v >= 1024 && i < 4) {
    v /= 1024;
    i += 1;
  }
  return (i && v < 10 ? v.toFixed(1) : Math.round(v)) + ' ' + ['B', 'KB', 'MB', 'GB', 'TB'][i];
};
export const ease = 'cubic-bezier(.22,.72,.2,1)';
export const MONTHS = [
  'January',
  'February',
  'March',
  'April',
  'May',
  'June',
  'July',
  'August',
  'September',
  'October',
  'November',
  'December',
];
export const when = (d?: any) => {
  d = d instanceof Date ? d : new Date(typeof d === 'number' ? d * 1000 : String(d).replace(' ', 'T'));
  return isNaN(+d) ? '' : d.getDate() + ' ' + MONTHS[d.getMonth()] + ' ' + d.getFullYear();
};
export const ago = (t?: any) => {
  if (!t) return '';
  const d = new Date(t * 1000),
    n = Math.round((new Date().setHours(0, 0, 0, 0) - new Date(+d).setHours(0, 0, 0, 0)) / 864e5);
  return n <= 0
    ? 'today'
    : n === 1
      ? 'yesterday'
      : n < 7
        ? 'on ' + ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'][d.getDay()]
        : 'on ' + when(d);
};
export const clock = (text?: any) => {
  const d = new Date(String(text).replace(' ', 'T'));
  if (isNaN(+d)) return text || 'Earlier';
  const day = ago(+d / 1000).replace(/^on /, '');
  return day[0].toUpperCase() + day.slice(1) + ', ' + String(d.getHours()).padStart(2, '0') + ':' + String(d.getMinutes()).padStart(2, '0');
};
export const artOf = (m?: any) => m.art || '=' + (m.n || '');

/** What a view gets: everything its page wants to show, and `k` for the parts that every page has. */
export type Shown = { v: any };

/* One page. Its own state is kept while the window is open. */
export class Page {
  [key: string]: any;
  constructor(app?: any, state?: any) {
    this.app = app;
    this.state = state || {};
    this.tm = {};
  }
  get s() {
    return this.app.state.s;
  }
  get o() {
    return this.app.state.s.options;
  }
  setState(o?: any) {
    this.state = {
      ...this.state,
      ...(typeof o === 'function' ? o(this.state) : o),
    };
    this.app.draw();
  }
  later(key?: any, fn?: any, ms?: any) {
    clearTimeout(this.tm[key]);
    this.tm[key] = setTimeout(fn, ms);
  }
  vals() {
    return {};
  }
}
