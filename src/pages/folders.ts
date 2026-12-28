import { api } from '../lib/api';
import { Page, plural } from '../lib/page';

/* ---------------------------------------------------------------- Folders */
export const NONE: any = {
    g: 'Not now',
    m: 'Not now',
    l: 'Not now',
    v: 'I don’t use VISE',
  },
  KINDS = ['g', 'm', 'l', 'v'],
  NO_ROWS = () => ({
    g: [],
    m: [],
    l: [],
    v: [],
  });
export const cut = (p?: any) => {
  const i = Math.max(p.lastIndexOf('\\'), p.lastIndexOf('/')) + 1;
  return [p.slice(0, i), p.slice(i)];
};
export class FoldersPage extends Page {
  [key: string]: any;
  constructor(app?: any) {
    super(app, {
      l: null,
      f: null,
      main: null,
      open: '',
      busy: '',
      p: 0,
      t: '',
      n: 0,
      saved: false,
    });
  }
  get back() {
    return !this.first && (this.s.game.ready || !!this.s.game.mods);
  }
  unmount() {
    this.first = false;
  }
  mount() {
    this.state = {
      ...this.state,
      f: null,
      l: null,
      main: null,
      open: '',
    };
    api('folders')
      .then((r) => {
        this.setState({
          l: r.found,
          f: r.now,
        });
      })
      .catch(this.app.wrong);
  }
  searching = (d?: any) =>
    this.setState({
      t: d.t,
      p: d.p,
    });
  merge = (rows?: any, own?: any) => {
    const l = this.state.l || NO_ROWS(),
      o: any = {};
    KINDS.forEach((k) => {
      const a = own ? rows[k].concat(l[k]) : l[k].concat(rows[k]);
      o[k] = a.filter((r, i) => a.findIndex((q) => q[0].toLowerCase() === r[0].toLowerCase()) === i);
    });
    return o;
  };
  search = () => {
    if (this.state.busy) return;
    this.setState({
      busy: 'search',
      open: '',
      main: null,
      p: 0.05,
      t: 'Checking where games are usually installed',
    });
    api('search_folders')
      .then((r) => {
        const l = this.merge(r),
          f: any = {
            ...this.state.f,
          },
          bad = (k?: any) => (l[k].find((x) => x[0] === f[k]) || [0, []])[1].some((t) => t[1] === 'warn');
        KINDS.forEach((k) => {
          if (r.pick[k] && (!f[k] || (k !== 'm' && bad(k)))) f[k] = r.pick[k];
        });
        this.setState({
          busy: '',
          l,
          f,
          n: this.state.n + 1,
        });
        const any = KINDS.some((k) => r[k].length);
        this.app.toast(
          !any ? 'Nothing was found' : r.pick.g ? 'Found your game' : 'Your game wasn’t found',
          !any
            ? 'Choose your game folder yourself.'
            : r.pick.g
              ? 'Check the folders, then save.'
              : 'Choose its folder yourself. The other folders that were found are filled in.',
          r.pick.g
            ? {}
            : {
                kind: 'warn',
              },
        );
      })
      .catch((why) => {
        this.setState({
          busy: '',
        });
        this.app.wrong(why);
      });
  };
  main = () => this.app.quiet('pick_folder', 'Choose your game folder').then((p) => p && this.use(p));
  use = (p?: any) => {
    const name = cut(p)[1] || p;
    this.setState({
      busy: name,
    });
    this.app
      .do('inspect_folder', p)
      .then((r) => {
        const l = this.merge(r.found, true),
          f: any = {
            ...this.state.f,
          };
        KINDS.forEach((k) => {
          if (r.pick[k]) f[k] = r.pick[k];
        });
        this.setState({
          busy: '',
          l,
          f,
          main: {
            name: r.name,
            n: r.n,
            miss: r.miss,
          },
          n: this.state.n + 1,
        });
        if (r.miss.length)
          this.app.toast(r.miss[0][0], r.miss[0][1], {
            kind: 'warn',
          });
        else this.app.toast('Found your game', 'Your folders are filled in.');
      })
      .catch(() =>
        this.setState({
          busy: '',
        }),
      );
  };
  dropped = (list?: any, from?: any) => {
    const d = list.find((x) => x.dir);
    if (!d)
      return this.app.toast('That isn’t a folder', 'Drop the whole game folder here.', {
        kind: 'warn',
      });
    if (this.state.busy) return;
    const go = () => this.use(d.path);
    if (from !== 'folders') this.app.go('folders', () => setTimeout(go, 60));
    else go();
  };
  other = (k?: any) => () =>
    this.app
      .quiet(
        'pick_folder',
        {
          g: 'Choose your game folder',
          m: 'Choose your mods folder',
          l: 'Choose the folder of your launcher',
          v: 'Choose your VISE folder',
        }[k],
      )
      .then(
        (p) =>
          p &&
          this.app.do('tags', p, k).then((t) => {
            const l = this.merge(
              {
                ...NO_ROWS(),
                [k]: [[p, t]],
              },
              true,
            );
            this.setState({
              l,
              f: {
                ...this.state.f,
                [k]: p,
              },
              open: '',
            });
            if (t.some((x) => x[1] === 'warn'))
              this.app.toast(cut(p)[1] + ' selected', 'Check that it’s the right folder.', {
                kind: 'warn',
              });
            else this.rest(k, p);
          }),
      )
      .catch(() => {});
  /* One good folder often holds the others too, so rows that are still empty are filled in from it. */
  rest = (k?: any, p?: any) => {
    const empty = KINDS.filter((q) => q !== k && !this.state.f[q]);
    if (!empty.length) return;
    api('inspect_folder', p)
      .then((r) => {
        const l = this.merge(r.found),
          f: any = {
            ...this.state.f,
          },
          got = [];
        empty.forEach((q) => {
          if (r.pick[q] && !f[q]) {
            f[q] = r.pick[q];
            got.push(q);
          }
        });
        if (got.length) {
          this.setState({
            l,
            f,
            n: this.state.n + 1,
          });
          this.app.toast('More folders were found', 'They are filled in below. Check them, then save.');
        }
      })
      .catch(() => {});
  };
  keep = (e?: any) => {
    e.preventDefault();
    e.stopPropagation();
    const f = this.state.f,
      A = this.app,
      was = this.back;
    A.do('save_folders', f.g || '', f.m || '', f.l || '', f.v || '')
      .then(() => {
        A.toast('Folders saved', 'You can change them in Settings.');
        A.go(was ? 'settings' : 'library');
      })
      .catch(() => {});
  };
  vals() {
    const s = this.state,
      A = this.app,
      l = s.l || NO_ROWS(),
      f = s.f || {},
      busy = !!s.busy,
      look = s.busy === 'search',
      hot = A.state.k.hot,
      M = s.main;
    const part = (k?: any) => {
      const p = f[k] || '',
        r = l[k].find((x) => x[0] === p),
        c = cut(p),
        tag = (t?: any) => ({
          t: t[0],
          c: 'tg ' + t[1],
        }),
        any = l[k].length > 0;
      return {
        f: 'n' + s.n,
        other: this.other(k),
        set: !!p && !busy,
        un: !p || busy,
        a: c[0],
        b: c[1],
        tags: busy || !r ? [] : r[1].map(tag),
        many: !busy && any,
        few: busy || !any,
        open: s.open === k,
        fold: s.open === k && !busy ? 'fold on' : 'fold',
        flip: () =>
          this.setState({
            open: s.open === k ? '' : k,
          }),
        warn: !busy && !!r && r[1].some((t) => t[1] === 'warn'),
        wt: {
          g: 'game_scarlett_master.exe isn’t in this folder. Choose the folder it’s in.',
          m: 'ViceHook isn’t in this folder, so most mods won’t load from it.',
          l: 'No launcher that Nyxara knows is in this folder, so it can’t start the game from it.',
          v: 'vise_core.dll isn’t in this folder, so VISE mods won’t load.',
        }[k],
        rows: busy
          ? []
          : l[k].concat([['', []]]).map(([q, tags]) => {
              const d = cut(q);
              return {
                key: q,
                a: d[0],
                b: q ? d[1] : NONE[k],
                dir: !!q,
                pc: q ? 'fp2' : 'fn2',
                on: p === q,
                c: p === q ? 'fo on' : 'fo',
                has: tags.length > 0,
                tags: tags.map(tag),
                go: () =>
                  this.setState({
                    f: {
                      ...f,
                      [k]: q,
                    },
                  }),
              };
            }),
      };
    };
    const g = part('g'),
      v = part('v'),
      done = !busy && !hot && (!!M || !!f.g || !!f.m),
      can = !busy && (!!f.m || !!f.g) && !g.warn && !v.warn;
    return {
      main: this.main,
      hIdle: !busy && !done,
      hBusy: busy,
      hDone: done,
      mk: busy ? 'w' : done ? 'd' + (M ? M.name + M.n : '') : 'i',
      mt: look
        ? 'Looking for your game'
        : busy
          ? 'Looking through ' + s.busy
          : hot
            ? 'Let go to use this folder'
            : done
              ? M
                ? M.name
                : 'Your folders are set'
              : 'Drop your game folder here',
      mx: M ? plural(M.n, 'file') + ' checked' : 'Check them below, then save.',
      mc: hot ? 'mfc hot' : done ? 'mfc dn' : 'mfc',
      fl: busy ? 'fl dim' : 'fl',
      me: M
        ? M.miss.map(([t, x]) => ({
            t,
            x,
          }))
        : [],
      g,
      m: part('m'),
      l: part('l'),
      v: part('v'),
      busy,
      again: this.search,
      where: s.t || 'Checking every file inside',
      ps: look ? s.p : 0.4,
      can,
      cant: !can,
      keep: this.keep,
      save: this.back ? 'Save folders' : 'Save and continue',
      to: this.back ? '#settings' : '#library',
      skip: this.back ? 'Cancel' : 'Skip for now',
      note:
        busy || can
          ? ''
          : g.warn
            ? 'That is not your game folder.'
            : v.warn
              ? 'That is not your VISE folder.'
              : 'Nyxara needs your game folder or a mods folder before you can save.',
      foot: look ? 'Searching your PC' : f.g ? 'Game folder chosen' : 'No game folder chosen yet',
    };
  }
}
