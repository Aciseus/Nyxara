import { api } from '../lib/api';
import { Page, plural } from '../lib/page';

export /* ---------------------------------------------------------------- Logs */
class LogsPage extends Page {
  [key: string]: any;
  constructor(app?: any) {
    super(app, {
      tab: 'activity',
      q: '',
      only: false,
      d: null,
      busy: false,
      file: 0,
    });
  }
  updated() {
    const el = this.box;
    if (el && this.stick !== false) el.scrollTop = el.scrollHeight;
  }
  mount() {
    this.stick = true;
  }
  ref = (el?: any) => {
    this.box = el;
    if (el)
      el.addEventListener(
        'scroll',
        () => {
          this.stick = el.scrollHeight - el.clientHeight - el.scrollTop < 40;
        },
        {
          passive: true,
        },
      );
  };
  look = () => {
    if (this.state.busy) return;
    this.setState({
      tab: 'crash',
      busy: true,
    });
    this.app
      .do('diagnose')
      .then((d) =>
        this.setState({
          d,
          busy: false,
        }),
      )
      .catch(() =>
        this.setState({
          busy: false,
        }),
      );
  };
  vals() {
    const s = this.state,
      A = this.app,
      q = s.q.toLowerCase(),
      L = A.first.log,
      d = s.d,
      raw = s.tab === 'crash' ? [] : L[s.tab],
      lines = raw.filter((l) => (!s.only || l[1] !== 'info') && (!q || l[2].toLowerCase().includes(q))),
      text = () => lines.map((l) => (l[0] ? l[0] + ' ' : '') + l[2]).join('\n');
    return {
      tabs: [
        ['activity', 'What Nyxara did', L.activity.length],
        ['loader', 'The game', L.loader.length],
        ['crash', 'Crash help', ''],
      ].map(([k, t, n]) => ({
        key: k,
        t,
        n,
        on: s.tab === k,
        b: s.tab === k ? 'var(--s5)' : 'transparent',
        k: s.tab === k ? 'var(--tx)' : 'var(--mid)',
        go: () =>
          k === 'crash' && !d
            ? this.look()
            : ((this.stick = true),
              this.setState({
                tab: k,
              })),
      })),
      list: s.tab !== 'crash',
      crash: s.tab === 'crash',
      ref: this.ref,
      q: s.q,
      onQ: (e) =>
        this.setState({
          q: e.target.value,
        }),
      only: {
        c: s.only ? 'ch on' : 'ch',
        go: () =>
          this.setState({
            only: !s.only,
          }),
      },
      lines: lines.slice(-1200).map((l, key) => ({
        key,
        a: l[0],
        x: l[2],
        c: 'lg1 ' + l[1],
      })),
      none: !lines.length,
      nx: raw.length
        ? 'Nothing matches.'
        : s.tab === 'loader'
          ? 'Start the game and its messages appear here.'
          : 'Nothing has happened yet.',
      copy: () => A.copy(text(), 'Copied'),
      clear: () =>
        A.quiet('clear_log', s.tab).then(() => {
          L[s.tab] = [];
          A.draw();
        }),
      report: () => {
        A.toast('Making a report', '', {
          id: 'rp',
          load: true,
        });
        api('report')
          .then((f) =>
            A.toast('Report saved', f, {
              id: 'rp',
            }),
          )
          .catch((why) => {
            A.drop('rp');
            A.wrong(why);
          });
      },
      folder: () => A.quiet('open_folder', 'logs'),
      busy: s.busy,
      again: this.look,
      find: () => A.broken('start'),
      sus: !!(d && d.suspect),
      who: d && d.suspect,
      line: d && d.line,
      nosus: !!d && !d.suspect,
      events: d
        ? d.events.map((e, key) => ({
            key,
            x: e,
          }))
        : [],
      noev: !!d && !d.events.length,
      files: d
        ? d.logs.map((f, i) => ({
            key: f.n,
            t: f.n,
            c: i === s.file ? 'ch on' : 'ch',
            go: () =>
              this.setState({
                file: i,
              }),
          }))
        : [],
      nofiles: !!d && !d.logs.length,
      filetext: d && d.logs[s.file] ? d.logs[s.file].x : '',
      foot: s.tab === 'crash' ? 'Nothing is sent anywhere' : plural(lines.length, 'line'),
    };
  }
}
