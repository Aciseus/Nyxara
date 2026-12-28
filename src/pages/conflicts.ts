import { api } from '../lib/api';
import { Page, artOf, plural } from '../lib/page';

export /* ---------------------------------------------------------------- Conflicts */
class ConflictsPage extends Page {
  [key: string]: any;
  constructor(app?: any) {
    super(app, {
      v: '',
      d: null,
      p: [],
      dirty: false,
    });
  }
  items() {
    return this.s.conflicts
      .map((c) => ({
        ...c,
        id: 'c' + c.key,
      }))
      .concat(
        this.s.issues
          .filter((i) => i.mod)
          .map((i) => ({
            ...i,
            id: 'i' + i.mod + i.code,
            issue: true,
          })),
        this.s.mods
          .filter((m) => m.flag === 'wait')
          .map((m) => ({
            id: 'w' + m.id,
            issue: true,
            mod: m.id,
            x: m.why,
            code: '',
          })),
      );
  }
  cur() {
    const l = this.items();
    return l.find((x) => x.id === this.state.v) || l.find((x) => x.state === 'open') || l.find((x) => x.issue) || l[0];
  }
  load = (force?: any) => {
    const c = this.cur(),
      mark = c && !c.issue ? c.key + c.state + c.mods.join() + this.s.profile : '';
    if (!force && mark === this.mark) return;
    this.mark = mark;
    if (!mark) {
      if (this.state.d)
        this.setState({
          d: null,
        });
      return;
    }
    api('conflict', c.key)
      .then((d) => {
        if (this.mark === mark)
          this.setState({
            d: {
              ...d,
              key: c.key,
            },
            p: d.picked,
            dirty: false,
          });
      })
      .catch(() =>
        this.setState({
          d: null,
        }),
      );
  };
  mount() {
    this.mark = '';
    this.load();
  }
  updated() {
    this.load();
  }
  again = () => {
    this.app.toast('Checking your mods', '', {
      id: 'ck',
      load: true,
    });
    this.app.quiet('by_hand').then(() => {
      const n = this.s.conflicts.filter((c) => c.state === 'open');
      this.mark = '';
      this.load(true);
      this.app.toast(
        n.length ? plural(n.length, 'conflict') + ' found' : 'No conflicts found',
        n.length ? n[0].n + ' needs a decision.' : '',
        {
          id: 'ck',
          kind: n.length ? 'warn' : 'ok',
        },
      );
    });
  };
  save = (picked?: any) => {
    const c = this.cur();
    this.setState({
      v: c.id,
    });
    return this.app
      .do('save_picks', c.key, picked)
      .then(() =>
        this.app.toast('Merged file saved', 'Deploy to use it in the game.', {
          undo: () => this.app.quiet('save_picks', c.key, null),
        }),
      )
      .catch(() => this.load(true));
  };
  /* For files without lines, the mod that should win has to load last of the ones that share the file. */
  last = (c?: any, id?: any) => {
    const A = this.app,
      e = A.entries(),
      me = e.find((x) => x.id === id),
      rest = e.filter((x) => x.id !== id),
      at = Math.max(...c.mods.filter((m) => m !== id).map((m) => rest.findIndex((x) => x.id === m)));
    rest.splice(at + 1, 0, me);
    A.edit(rest, A.mod(id).n + ' wins now', 'It loads later than the others.');
  };
  vals() {
    const s = this.state,
      A = this.app,
      l = this.items(),
      c = this.cur(),
      pick = (x?: any) => ({
        key: x.id,
        c: c && x.id === c.id ? 'li on' : 'li',
        go: () =>
          this.setState({
            v: x.id,
          }),
      }),
      bad = l.filter((x) => x.issue),
      open = l.filter((x) => x.state === 'open'),
      done = l.filter((x) => !x.issue && x.state !== 'open'),
      nm = (id?: any) =>
        (
          A.mod(id) || {
            n: id,
          }
        ).n;
    const row = (x?: any) => ({
      ...pick(x),
      n: x.issue ? nm(x.mod) : x.n,
      x: x.issue
        ? x.x
        : x.state === 'open'
          ? x.names.join(', ')
          : x.state === 'merged'
            ? 'Merged copy in use'
            : x.state === 'same'
              ? 'Both bring the same file'
              : x.names[x.names.length - 1] + ' wins by load order',
    });
    const base = {
      again: this.again,
      open: open.map(row),
      clear: !open.length,
      bad: bad.map(row),
      nobad: !bad.length,
      done: done.map(row),
      nodone: !done.length,
      vk: c ? c.id : '',
      is: {
        none: !c,
      },
      sides: [],
      rows: [],
      foot:
        (open.length ? plural(open.length, 'conflict') : 'No conflicts') +
        (bad.length ? ', ' + plural(bad.length, 'mod') + ' with a problem' : ''),
    };
    if (!c) return base;
    if (c.issue) {
      const m = A.mod(c.mod) || {
        n: c.mod,
        id: '',
        v: '',
        by: '',
      };
      return {
        ...base,
        is: {
          field: true,
        },
        n: m.n,
        art: artOf(m),
        fv: 'Version ' + m.v + (m.by ? ' by ' + m.by : ''),
        fx: c.x + ' It’s switched ' + (m.on ? 'on.' : 'off.'),
        fo: c.code !== 'dep-order',
        fix: () => A.page('library').update(m.id),
        ft: m.on ? 'Turn off' : 'Turn on',
        fturn: () => A.turn(m.id),
        frm: () => A.gone([m.id]),
      };
    }
    if (c.state === 'order' || c.state === 'same')
      return {
        ...base,
        is: {
          road: true,
        },
        n: c.n,
        rx:
          c.names.slice(0, -1).join(', ') +
          ' and ' +
          c.names[c.names.length - 1] +
          (c.state === 'same'
            ? ' bring exactly the same file, so it doesn’t matter which one is used.'
            : ' both change this file. ' +
              c.names[c.names.length - 1] +
              ' loads later, so its version is used. You don’t need to do anything.'),
      };
    const d = s.d && s.d.key === c.key ? s.d : null,
      rows = d && d.rows,
      n = s.p.filter((x) => x).length,
      N = rows ? rows.length : 0,
      A1 = c.names[0],
      B1 = c.names[c.names.length - 1],
      saved = c.state === 'merged' && !s.dirty,
      all = (x?: any) => {
        const p = s.p.map(() => x);
        this.setState({
          p,
          dirty: true,
        });
        A.toast('Using all of ' + (x ? B1 : A1), 'Save the merged file to keep this.');
      };
    return {
      ...base,
      is: {
        time: true,
      },
      n: c.n,
      who: c.state === 'merged' ? 'The merged copy is used for both mods.' : B1 + ' wins right now because it loads later.',
      sides: c.mods.map((id, i) => {
        const m = A.mod(id) || {
          n: c.names[i],
          o: i + 1,
          id,
        };
        return {
          key: id,
          n: m.n,
          art: artOf(m),
          x: 'Loads at place ' + m.o,
          use: () => (rows ? all(i) : this.last(c, id)),
        };
      }),
      lines: !!rows && N > 0,
      an: A1,
      bn: B1,
      rows: (rows || []).map((r, i) => {
        const set = (x?: any) => () =>
          this.setState({
            p: s.p.map((v, j) => (j === i ? x : v)),
            dirty: true,
          });
        return {
          key: i,
          n: r.name,
          a: r.one,
          b: r.two,
          a1: !s.p[i],
          b1: !!s.p[i],
          ac: s.p[i] ? 'pk' : 'pk on',
          bc: s.p[i] ? 'pk on' : 'pk',
          ga: set(0),
          gb: set(1),
        };
      }),
      auto: !!d && d.auto && (c.state !== 'merged' || !d.saved),
      autoT: c.state === 'merged' ? 'Stop combining' : 'Combine by itself',
      autoGo: () => {
        const on = c.state !== 'merged';
        this.setState({
          v: c.id,
        });
        A.do('combine', c.key, on)
          .then((x) => {
            this.mark = '';
            A.toast(
              on ? 'Both mods are combined' : 'The load order decides again',
              on && x.length
                ? 'Both change ' + x.slice(0, 3).join(', ') + '. There, ' + B1 + ' wins.'
                : on
                  ? 'Deploy to use it in the game.'
                  : '',
            );
          })
          .catch(() => {});
      },
      sum: !d
        ? 'Comparing the files'
        : saved
          ? 'Saved. Nyxara uses the merged copy next time you deploy.'
          : rows
            ? N - n + ' from ' + A1 + ', ' + n + ' from ' + B1 + '. The original files stay untouched.'
            : 'These files can’t be shown line by line. Choose the mod whose file you want.',
      saveLabel: saved ? 'Saved' : 'Save merged file',
      save: () => (saved ? A.toast('Already saved', 'The merged copy is in use.') : this.save(s.p)),
    };
  }
}
