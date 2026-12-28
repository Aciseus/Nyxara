import { api } from '../lib/api';
import { Page, plural } from '../lib/page';
import { clockOf } from '../viewer/film';
import { STAGES } from '../viewer/stage';

/* The game's own files. The program reads every archive once and remembers it; here they are only asked for. */
export const TABS = [
  'Explorer',
  'Vehicles',
  'Characters',
  'Clothes',
  'Weapons',
  'Animations',
  'Cutscenes',
  'Audio',
  'Text',
  'Shaders',
  'Map',
  'Interiors',
  'Mining',
  'Tools',
];
export const ABOUT: any = {
  Vehicles: 'Their names and classes come from the folders of the game’s own archives.',
  Characters: 'Every person and animal model in the game.',
  Clothes: 'Clothes, hair and the other parts characters are made of.',
  Weapons: 'Weapon models, with the parts that belong to them.',
  Animations: 'Every clip dictionary in the animation archives.',
  Cutscenes: 'Cutscene clips and the game’s videos.',
  Audio: 'Speech, music and effects.',
  Text: 'Every line the game shows, in every language it has.',
  Shaders: 'Every effect the graphics card runs for the game.',
  Map: 'The files that place the world and say what it is made of.',
  Interiors: 'Map files of rooms and buildings you can enter.',
  Mining: 'How much of every archive has been read, and what is in it.',
};
/* What is being read, in the words of each tab. */
export const READS: any = {
  Explorer: 'Indexing your game',
  Vehicles: 'Indexing the vehicles',
  Characters: 'Indexing the characters',
  Clothes: 'Indexing the clothes',
  Weapons: 'Indexing the weapons',
  Animations: 'Indexing the animations',
  Cutscenes: 'Indexing the cutscenes',
  Audio: 'Indexing the sounds',
  Text: 'Indexing the text',
  Shaders: 'Indexing the shaders',
  Map: 'Indexing the map files',
  Interiors: 'Indexing the interiors',
  Mining: 'Indexing your game',
};
export const reads = (r?: any) => (!r ? '' : r.do === 'read' && /\.(rpf|ttpf)/i.test(r.t) ? 'Reading ' + r.t : r.t);
/* What the big archives are for, by their names in the game folder. */
export const INSIDE: any = {
  'levels.rpf': 'The map and everything placed in it',
  'audio.rpf': 'Speech, music and sound effects',
  'movies.rpf': 'The game’s videos',
  'navmeshes.rpf': 'Where people and cars can go',
  'anim.rpf': 'Animations',
  'shaders.rpf': 'Programs for the graphics card',
  'textures.rpf': 'Textures shared by many models',
  'packs.rpf': 'Models for characters, vehicles and props',
  'script.rpf': 'The game’s scripts',
  'data.rpf': 'Game data and text',
  'common.rpf': 'Settings and shared data',
  'appdata0.rpf': 'Start-up data',
  'core_restofworld.rpf': 'World files loaded while you play',
  ttdb: 'Texture stores, sorted by what they are for',
};
export class RpfPage extends Page {
  [key: string]: any;
  constructor(app?: any) {
    super(app, {
      tab: 'Explorer',
      info: null,
      tree: [],
      openT: {},
      at: {
        a: '',
        i: '',
      },
      list: null,
      err: '',
      read: null,
      q: '',
      shut: {},
      mine: false,
      changes: [],
      li: null,
      files: false,
      g: '',
      count: 400,
      menu: false,
      mi: 'archives',
      mrows: null,
      sel: '',
      view: null,
      wide: false,
      mode: 'look',
      off: [],
      parts: [],
      flat: false,
      to: null,
      lens: {},
    });
    this.hist = [];
  }
  tabsRef = (el?: any) => {
    this.tabsEl = el;
  };
  lineRef = (el?: any) => {
    this.line = el;
  };
  tabKey = (e?: any) => {
    const d = {
      ArrowRight: 1,
      ArrowLeft: -1,
    }[e.key];
    if (!d) return;
    const a = [...this.tabsEl.querySelectorAll('.tb')],
      i = a.indexOf(document.activeElement);
    if (i < 0) return;
    e.preventDefault();
    const n = a[(i + d + a.length) % a.length];
    n.focus();
    n.click();
  };
  moveLine = () => {
    const b = this.tabsEl && this.tabsEl.querySelector('[data-t="' + this.state.tab + '"]'),
      l = this.line;
    if (!b || !l) return;
    const t = 'translateX(' + b.offsetLeft + 'px)',
      w = b.offsetWidth + 'px';
    if (t + w === this.lt && l.style.width) return;
    const glide = this.lt && this.last !== this.state.tab && !this.app.still();
    l.style.transition = glide ? 'transform .5s cubic-bezier(.3,.8,.2,1),width .5s cubic-bezier(.3,.8,.2,1)' : 'none';
    l.style.width = w;
    l.style.transform = t;
    l.style.opacity = 1;
    if (glide) {
      const e = this.tabsEl,
        x = b.offsetLeft - (e.clientWidth - b.offsetWidth) / 2;
      if (e.scrollWidth > e.clientWidth)
        e.scrollTo({
          left: x,
          behavior: 'smooth',
        });
    }
    this.lt = t + w;
    this.last = this.state.tab;
  };
  mount() {
    this.lt = '';
    this.ro = new ResizeObserver(this.moveLine);
    this.tabsEl.querySelectorAll('.tb').forEach((b) => this.ro.observe(b));
    this.away = (e) => {
      if (this.state.menu && !e.composedPath().some((n) => n.dataset && n.dataset.dd))
        this.setState({
          menu: false,
        });
    };
    document.addEventListener('pointerdown', this.away);
    this.refresh();
  }
  unmount() {
    this.ro.disconnect();
    document.removeEventListener('pointerdown', this.away);
  }
  updated() {
    this.moveLine();
  }
  onKey = (e?: any) => {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'f') {
      const i = this.app.rootEl.querySelector('header input');
      if (i) {
        e.preventDefault();
        i.focus();
      }
    } else if (e.altKey && e.key === 'ArrowLeft') this.back();
  };
  refresh = () => {
    this.app.quiet('rpf_info').then((info) => {
      if (!info) return;
      this.setState({
        info,
      });
      if (info.game) {
        if (!this.state.tree.length || this.treeOf !== info.root) {
          this.treeOf = info.root;
          api('rpf_tree')
            .then((tree) =>
              this.setState({
                tree,
              }),
            )
            .catch(() => {});
        }
        if (!this.state.list) this.open(this.state.at, true);
        this.mineNow();
        if (info.some) this.fill();
        if (!info.stopped) this.wake();
      }
    });
  };
  mineNow = () =>
    api('rpf_changes')
      .then((changes) =>
        this.setState({
          changes,
        }),
      )
      .catch(() => {});
  /* Reads what has not been read yet. This happens by itself as soon as a tab is opened. */
  wake = () => {
    const info = this.state.info;
    if (!info || !info.game || !info.tool || this.state.read || info.reading) return;
    if (!info.ready || info.old || !info.world) this.start();
  };
  start = (again?: any) => {
    this.setState({
      err: '',
      read: {
        t: '',
        p: 0,
        open: true,
      },
    });
    return this.app.do('rpf_read', again === true, this.state.tab).catch(() =>
      this.setState({
        read: null,
      }),
    );
  };
  reading = (d?: any) => {
    if (d.on) {
      const info = d.info && d.info.game !== undefined ? d.info : this.state.info,
        part = d.do + (d.t.match(/^.*?\.(rpf|ttpf)/i) || [''])[0];
      this.setState({
        read: {
          ...d,
          halt: this.state.read && this.state.read.halt,
        },
        info,
      });
      if (part !== this.partWas) {
        this.partWas = part;
        this.later(
          'part',
          () => {
            if (this.app.state.page !== 'rpf') return;
            api('rpf_info')
              .then((i) => {
                this.setState({
                  info: i,
                });
                if (i.some && !['Explorer', 'Text'].includes(this.state.tab)) this.fill();
              })
              .catch(() => {});
          },
          700,
        );
      }
      return;
    }
    this.setState({
      read: null,
      err: d.t || '',
      mrows: null,
      info: d.info && d.info.game !== undefined ? d.info : this.state.info,
    });
    if (!d.t && !d.stopped)
      this.app.toast(
        'Everything is indexed',
        this.state.info && this.state.info.sum.files
          ? plural(this.state.info.sum.files, 'file') + ' listed. It opens straight away from now on.'
          : '',
      );
    if (d.stopped) this.app.toast('Indexing stopped', 'What was read so far is kept. Press Index to go on.');
    if (this.app.state.page === 'rpf') {
      if (this.state.tab === 'Explorer' && !this.state.mine) this.open(this.state.at, true);
      if (this.state.info.some) this.fill();
    }
  };
  read = (again?: any) => {
    if (this.state.read) return this.halt();
    const info = this.state.info;
    if (!info || !info.game) return this.app.go('folders');
    if (again !== true && info.ready && !info.old && info.world)
      return this.app.ask(
        {
          t: 'Everything is indexed',
          x:
            plural(info.sum.files, 'file') +
            ' in ' +
            plural(info.sum.archives, 'archive') +
            '. New and changed archives are noticed by themselves.',
          yes: 'OK',
          no: 'Index again',
          noFn: () => this.start(true),
        },
        () => {},
      );
    this.start(again);
  };
  halt = () => {
    if (!this.state.read) return;
    this.setState({
      read: {
        ...this.state.read,
        halt: true,
      },
    });
    this.app.quiet('rpf_stop');
  };
  /* ---- places ---- */
  spot = () => {
    const s = this.state;
    return {
      tab: s.tab,
      at: s.at,
      mine: s.mine,
      mi: s.mi,
      g: s.g,
    };
  };
  keep = () => {
    this.hist.push(this.spot());
    if (this.hist.length > 60) this.hist.shift();
  };
  open = (at?: any, quiet?: any) => {
    if (!quiet) this.keep();
    const mark = (this.om = (this.om || 0) + 1);
    this.setState({
      tab: 'Explorer',
      mine: false,
      at,
      list: this.state.list && quiet ? this.state.list : null,
      sel: quiet ? this.state.sel : '',
      view: quiet ? this.state.view : null,
      wide: false,
      ...(quiet
        ? {}
        : {
            q: '',
          }),
    });
    return api('rpf_folder', at.a, at.i, this.state.q, 0)
      .then((list) => {
        if (mark === this.om)
          this.setState({
            list,
          });
        return list;
      })
      .catch((why) => {
        if (mark === this.om) {
          this.setState({
            list: {
              folders: [],
              groups: [],
              n: 0,
              bad: String(why),
            },
          });
        }
      });
  };
  go = (tab?: any) => {
    if (tab === this.state.tab && !this.state.wide && !this.state.mine) return;
    this.keep();
    this.setState({
      tab,
      mine: false,
      q: '',
      g: '',
      count: 400,
      li: null,
      sel: '',
      view: null,
      wide: false,
      menu: false,
    });
    if (this.state.read) api('rpf_first', tab).catch(() => {});
    else this.wake();
    if (tab === 'Explorer') this.open(this.state.at, true);
    else this.fill();
  };
  back = () => {
    if (this.state.wide)
      return this.setState({
        wide: false,
      });
    const b = this.hist.pop();
    if (!b) return;
    this.setState({
      ...b,
      q: '',
      sel: '',
      view: null,
      li: null,
      mrows: null,
      wide: false,
    });
    if (b.tab === 'Explorer' && !b.mine) this.open(b.at, true);
    else this.fill();
  };
  up = () => {
    const { a, i } = this.state.at;
    if (this.state.tab !== 'Explorer') return this.go('Explorer');
    if (i)
      return this.open({
        a,
        i: i.split('/').slice(0, -1).join('/'),
      });
    if (a) this.open(this.parent(a));
  };
  /* A folder of the game, or an archive that may lie in another one. */
  parent = (a?: any) => {
    const p = a.split('/').slice(0, -1);
    let n = p.length;
    while (n && !/\.(rpf|ttpf)$/i.test(p[n - 1])) n -= 1;
    return n
      ? {
          a: p.slice(0, n).join('/'),
          i: p.slice(n).join('/'),
        }
      : {
          a: '',
          i: p.join('/'),
        };
  };
  fill = () => {
    const s = this.state,
      info = s.info;
    if (!info || !info.some) return;
    if (s.tab === 'Mining') {
      const w = s.mi;
      api('rpf_mining', w)
        .then(
          (mrows) =>
            this.state.mi === w &&
            this.setState({
              mrows,
            }),
        )
        .catch(this.app.wrong);
      return;
    }
    if (s.tab === 'Explorer' || s.tab === 'Tools') return;
    const mark = s.tab + s.q + s.g + s.count;
    this.lm = mark;
    (s.tab === 'Text' ? api('rpf_texts', s.q, s.g, s.count) : api('rpf_list', s.tab.toLowerCase(), s.q, s.g, s.count))
      .then((li) => {
        if (this.lm === mark) {
          this.setState({
            li,
          });
          if (s.tab === 'Audio') this.lengths(li.rows);
        }
      })
      .catch(this.app.wrong);
  };
  /* How many sounds each bank has and how long they are, a few banks at a time. */
  lengths = (rows?: any) => {
    const left = rows
      .map((f) => f.path)
      .filter((path) => !this.state.lens[path])
      .slice(0, 60);
    if (!left.length) return;
    const mark = this.lm;
    api('rpf_banks', left)
      .then((got) => {
        this.setState({
          lens: {
            ...this.state.lens,
            ...got,
          },
        });
        if (this.lm === mark && this.state.tab === 'Audio') this.later('len', () => this.lengths(rows), 60);
      })
      .catch(() => {});
  };
  search = (q?: any) => {
    this.setState({
      q,
      count: 400,
      ...(q && this.state.tab === 'Map'
        ? {
            flat: true,
          }
        : {}),
    });
    this.later('q', () => (this.state.tab === 'Explorer' ? this.open(this.state.at, true) : this.fill()), 220);
  };
  /* ---- one file ---- */
  look = (f?: any, wide?: any) => {
    this.setState({
      sel: f.path,
      file: f,
      view: null,
      mode: 'look',
      hex: null,
      words: null,
      like: null,
      off: [],
      parts: [],
      wide: !!wide,
    });
    this.later(
      'look',
      () => {
        const path = f.path;
        if (this.isSound(f))
          return this.setState({
            view: {
              kind: 'bank',
              files: [],
            },
          });
        api('rpf_view', path)
          .then(
            (view) =>
              this.state.sel === path &&
              this.setState({
                view,
              }),
          )
          .catch(
            (why) =>
              this.state.sel === path &&
              this.setState({
                view: {
                  kind: 'bad',
                  text: String(why),
                  files: [],
                },
              }),
          );
      },
      140,
    );
  };
  isSound = (f?: any) => /\.awc$/i.test(f.n) || f.t === 'Sound Bank';
  isShape = (f?: any) => /\.(zdr|zft)$/i.test(f.n);
  onMap = (f?: any) => {
    this.app
      .do('world_find', f.n.replace(/\.[^.]+$/, ''))
      .then((l) => {
        const one = l.find((x) => x.path === f.path) || l[0];
        if (!one)
          return this.app.toast('It does not stand on the map', 'It may be used by the game’s scripts or lie in an interior.', {
            kind: 'warn',
          });
        this.go('Map');
        this.setState({
          to: one.at,
          flat: false,
          wide: false,
        });
      })
      .catch(() => {});
  };
  pick = (f?: any) => {
    if (f.i === 'rp')
      return this.open({
        a: f.path,
        i: '',
      });
    this.look(f);
  };
  mode = (m?: any) => {
    const path = this.state.sel;
    this.setState({
      mode: m,
    });
    const bad = (k?: any) => (why) =>
      this.state.sel === path &&
      this.setState({
        [k]: {
          bad: String(why),
        },
      });
    if (m === 'hex' && !this.state.hex) this.hexAt(0);
    if (m === 'words' && !this.state.words)
      api('rpf_words', path)
        .then(
          (t) =>
            this.state.sel === path &&
            this.setState({
              words: {
                t,
              },
            }),
        )
        .catch(bad('words'));
    if (m === 'like' && !this.state.like)
      api('rpf_related', path)
        .then(
          (l) =>
            this.state.sel === path &&
            this.setState({
              like: {
                l,
              },
            }),
        )
        .catch(bad('like'));
  };
  hexAt = (start?: any) => {
    const path = this.state.sel;
    api('rpf_bytes', path, start)
      .then(
        (hex) =>
          this.state.sel === path &&
          this.setState({
            hex,
          }),
      )
      .catch((why) =>
        this.setState({
          hex: {
            bad: String(why),
            rows: [],
          },
        }),
      );
  };
  show = (f?: any) => {
    const p = this.parent(f.path);
    this.open(p).then(() => this.look(f));
  };
  pv = () => {
    const s = this.state,
      A = this.app,
      f = s.file,
      on = !!s.sel && !!f,
      v = s.view,
      m = s.mode,
      done = (t?: any) => (x) => {
        if (x) {
          A.toast(t, x);
          this.mineNow();
        }
      },
      shape = on && this.isShape(f);
    const o: any = {
        on,
        no: !on,
        tabs: [],
        facts: [],
        pics: [],
        rows: [],
        like: [],
        pl: [],
      },
      big = s.at.a && s.at.a.split('/').pop().toLowerCase(),
      ab = INSIDE[big || s.at.i.split('/').pop().toLowerCase()];
    if (!on)
      return {
        ...o,
        ht: ab && s.tab === 'Explorer' ? s.at.a.split('/').pop() || s.at.i.split('/').pop() : 'Choose a file',
        hx:
          ab && s.tab === 'Explorer' ? ab + '.' : 'You see what it looks like here. You can save a copy, or edit it for a mod of your own.',
      };
    const k = v && v.kind,
      hexm = m === 'hex',
      store = /\.ttpf$/i.test(f.in || '');
    Object.assign(o, {
      n: f.n,
      t: f.t || (f.g ? f.g : ''),
      open: () =>
        this.setState({
          wide: true,
        }),
      close: () =>
        this.setState({
          wide: false,
        }),
      tabs: [
        ['look', 'Preview\u2060'],
        ['hex', 'Bytes'],
        ['words', 'Names'],
        ['like', 'Related'],
      ].map(([key, t]) => ({
        key,
        t,
        on: m === key,
        b: m === key ? 'var(--s4)' : 'transparent',
        k: m === key ? 'var(--tx)' : 'var(--mid)',
        go: () => this.mode(key),
      })),
      facts: [
        f.g && ['Group', f.g],
        ['Size', f.s],
        ['Place', f.in || 'Game folder'],
        f.parts ? ['Parts', String(f.parts)] : null,
        f.o && ['Offset', f.o],
        f.h && ['Number', '0x' + f.h.toUpperCase()],
      ]
        .filter(Boolean)
        .map(([n, w]) => ({
          key: n,
          n,
          w,
        })),
      q: this.o.tex,
      off: s.off,
      parts: this.gotParts,
      ed: f.in !== '' && !!f.in,
      far: s.tab !== 'Explorer',
      show: () => this.show(f),
      edit: () =>
        A.do('rpf_edit', f.path)
          .then(done('A copy is open'))
          .catch(() => {}),
      repl: () =>
        A.do('rpf_replace', f.path)
          .then(done('Replaced in your mod'))
          .catch(() => {}),
      save: (worn) =>
        A.do('rpf_export', f.path, false, +worn || 0)
          .then(A.saved)
          .catch(() => {}),
      orig: () =>
        A.do('rpf_export', f.path, true)
          .then(A.saved)
          .catch(() => {}),
      path: f.path,
      shape: shape && m === 'look' && (!v || k === 'model'),
      plain: !(shape && m === 'look' && (!v || k === 'model')),
      map: shape && !!(s.info && s.info.world),
      onMap: () => this.onMap(f),
    });
    o.hasParts = k === 'model' && s.parts.length > 1;
    o.pl = s.parts.map((t) => ({
      key: t,
      t,
      on: !s.off.includes(t),
      go: () =>
        this.setState({
          off: s.off.includes(t) ? s.off.filter((x) => x !== t) : s.off.concat(t),
        }),
    }));
    o.fit = s.off.length ? s.parts.length - s.off.length + ' of ' + s.parts.length + ' shown' : '';
    o.all = () =>
      this.setState({
        off: [],
      });
    const say = (mt?: any) => {
      o.msg = true;
      o.mt = mt;
    };
    if (m === 'look') {
      if (k === 'bank') o.bank = true;
      else if (!v) {
        o.wait = true;
        o.wt = 'Opening ' + f.n;
      } else if (k === 'model') {
        o.model = true;
        o.src = v.files[0] && v.files[0].src;
      } else if (k === 'pictures') {
        o.pic = true;
        o.pc = v.files.length === 1 ? 'pics one' : 'pics';
        o.pics = v.files.map((x) => ({
          key: x.src,
          ...x,
        }));
        if (!v.files.length) {
          o.pic = false;
          say('These pictures can’t be shown. You can still save a copy.');
        }
      } else if (k === 'sound') {
        o.snd = true;
        o.pics = v.files.map((x) => ({
          key: x.src,
          ...x,
        }));
      } else if (k === 'text') {
        o.txt = true;
        o.text = v.text;
      } else if (k === 'hex')
        say('There is no picture of this kind of file. Bytes shows what is in it' + (store ? '.' : ', and Names the words in it.'));
      else say(v.text || 'This file can’t be shown.');
    } else if (hexm) {
      const x = s.hex;
      if (!x) {
        o.wait = true;
        o.wt = 'Reading the bytes';
      } else if (x.bad) say(x.bad);
      else {
        o.hex = true;
        o.rows = x.rows.map(([a, b, c]) => ({
          key: a,
          a,
          b,
          c,
        }));
        o.mb = x.size > 4096;
        o.prev = () => x.start > 0 && this.hexAt(x.start - 4096);
        o.next = () => x.start + 4096 < x.size && this.hexAt(x.start + 4096);
      }
    } else if (m === 'words') {
      const x = s.words;
      if (!x) {
        o.wait = true;
        o.wt = 'Looking for names';
      } else if (x.bad) say(x.bad);
      else if (!x.t.trim()) say('No readable names in this file.');
      else {
        o.txt = true;
        o.text = x.t;
      }
    } else {
      const x = s.like;
      if (!x) {
        o.wait = true;
        o.wt = 'Looking for related files';
      } else if (x.bad) say(x.bad);
      else if (!x.l.length) say('Nothing shares its name.');
      else {
        o.rel = true;
        o.like = x.l.map((r) => ({
          key: r.path,
          n: r.n,
          t: r.t,
          go: () => this.look(r, s.wide),
        }));
      }
    }
    return o;
  };
  gotParts = (parts?: any) => {
    if (parts.join() !== this.state.parts.join())
      this.setState({
        parts: parts.slice(0, 400),
      });
  };
  /* ---- folders and archives on the left ---- */
  rows = () => {
    const s = this.state,
      all = new Map();
    s.tree.forEach(([p, z]) => {
      const parts = p.split('/');
      parts.forEach((n, i) => {
        const q = parts.slice(0, i + 1).join('/');
        if (!all.has(q))
          all.set(q, {
            p: q,
            n,
            d: i + 1,
            pack: i === parts.length - 1,
            kids: false,
          });
        if (i < parts.length - 1) all.get(q).kids = true;
      });
    });
    const out = [],
      here = s.at.a ? s.at.a + (s.at.i ? '/' + s.at.i : '') : s.at.i,
      list = [...all.values()].sort((a, b) => {
        const x = a.p.split('/'),
          y = b.p.split('/');
        for (let i = 0; i < Math.min(x.length, y.length); i += 1)
          if (x[i] !== y[i]) {
            const ax = i === x.length - 1 && a.pack,
              by = i === y.length - 1 && b.pack;
            if (ax !== by) return ax ? 1 : -1;
            return x[i].localeCompare(y[i]);
          }
        return x.length - y.length;
      });
    const top = {
      key: '/',
      n: (s.info && s.info.root) || 'Game folder',
      pad: 12,
      kids: false,
      fo: true,
      rp: false,
      c: !s.mine && !here ? 'rw on' : 'rw',
      go: () =>
        this.open({
          a: '',
          i: '',
        }),
    };
    list.forEach((r) => {
      const up = r.p.split('/').slice(0, -1);
      if (up.some((_, i) => !s.openT[up.slice(0, i + 1).join('/')])) return;
      const is = !s.mine && here === r.p;
      out.push({
        key: r.p,
        n: r.n,
        pad: 12 + r.d * 12 + (r.kids ? 0 : 18),
        kids: r.kids,
        cv: s.openT[r.p] ? 'cv on' : 'cv',
        flip: (e) => {
          e.stopPropagation();
          this.setState({
            openT: {
              ...s.openT,
              [r.p]: !s.openT[r.p],
            },
          });
        },
        fo: !r.pack,
        rp: r.pack,
        c: is ? 'rw on' : 'rw',
        go: () => {
          if (r.kids && !s.openT[r.p])
            this.setState({
              openT: {
                ...s.openT,
                [r.p]: true,
              },
            });
          this.open(
            r.pack
              ? {
                  a: r.p,
                  i: '',
                }
              : {
                  a: '',
                  i: r.p,
                },
          );
        },
      });
    });
    return [top].concat(out);
  };
  vals() {
    const s = this.state,
      A = this.app,
      info = s.info || {},
      r = s.read,
      sum = info.sum || {},
      T = s.tab,
      tb: any = {},
      at = s.at,
      ready = !!info.ready,
      some = !!info.some,
      world = T === 'Map' && !s.flat && !s.wide,
      stage = STAGES.includes(T) && !s.files && !s.wide,
      gate =
        !info.game ||
        (T !== 'Explorer' &&
          !s.mine &&
          (world
            ? !info.world
            : !some || (!!r && !r.halt && T !== 'Mining' && T !== 'Tools' && !s.q && !s.g && !!s.li && !s.li.rows.length)));
    TABS.forEach((t) => {
      tb[t] = {
        c: T === t ? 'tb on' : 'tb',
        on: T === t,
        go: () => this.go(t),
      };
    });
    const sn: any = {
      ['i' + T]: true,
      run: !!r,
      p: r ? r.p : 0,
      w: r && r.open ? '100%' : (r ? r.p : 0) + '%',
      bar: r && r.open ? 'bus' : '',
      f: reads(r),
      a: r && !r.open ? Math.floor(r.p) + '%' : '',
      stop: this.halt,
    };
    if (!s.info) {
      sn.t = 'Opening your game files';
      sn.d = '';
    } else if (!info.game) {
      sn.t = 'Choose your game folder first';
      sn.d = 'Nyxara reads everything here from your own copy of the game.';
      sn.ask = true;
      sn.b = 'Choose folders';
      sn.go = () => A.go('folders');
    } else if (r) {
      const map = r.do === 'map';
      sn.t = map ? 'Building the map' : r.do === 'names' ? 'Looking for file names' : READS[T];
      sn.d = map
        ? 'Nyxara reads where everything stands from your own map files. This happens once; after that the map opens straight away.'
        : T === 'Map'
          ? 'The map is built as soon as your archives have been read.'
          : 'This happens once. The archives with these files come first, and you can keep using Nyxara.';
    } else {
      sn.t = T === 'Map' ? 'The map has not been built yet' : T + ' has not been indexed yet';
      sn.d = (ABOUT[T] || '') + ' Indexing was stopped. Press Index to go on.';
      sn.ask = true;
      sn.b = 'Index';
      sn.go = () => this.start();
    }
    if (r && r.halt) sn.t = 'Stopping';
    const L = s.list,
      flip = (t?: any) => () =>
        this.setState({
          shut: {
            ...s.shut,
            [t]: !s.shut[t],
          },
        }),
      fi = (f?: any) => ({
        key: f.path,
        n: f.n,
        t: f.t,
        s: f.s,
        o: f.o,
        fo: false,
        rp: f.i === 'rp',
        bi: f.i === 'bi',
        tx: f.i === 'tx',
        fi: f.i === 'fi',
        c: f.path === s.sel ? 'rw on' : 'rw',
        go: () => this.pick(f),
      });
    const groups = L
      ? (L.folders.length
          ? [
              {
                t: 'Folder',
                n: L.folders.length,
                rows: L.folders,
                make: (n) => ({
                  key: n + '/',
                  n,
                  t: 'Folder',
                  s: '',
                  o: '',
                  fo: true,
                  c: 'rw',
                  go: () =>
                    this.open({
                      a: at.a,
                      i: at.i ? at.i + '/' + n : n,
                    }),
                }),
                raw: L.folders.length,
              },
            ]
          : []
        ).concat(
          L.groups.map((g) => ({
            t: g.t,
            n: g.n,
            rows: g.rows,
            make: fi,
            raw: g.n,
          })),
        )
      : [];
    const li = s.li,
      files = li ? li.rows : [],
      tx = T === 'Text',
      we = T === 'Weapons',
      cell = (t?: any, c?: any) => ({
        key: c + t,
        t,
        c,
      }),
      gs = li ? li.groups : [],
      col =
        {
          Vehicles: 'Class',
          Weapons: 'Class',
          Text: 'Label',
        }[T] || 'Group',
      crumbs = [];
    if (T === 'Explorer') {
      if (s.mine)
        crumbs.push({
          key: 'm',
          t: 'Your mod',
          own: true,
          go: () => {},
        });
      else {
        let a = '',
          seg = at.a ? at.a.split('/') : [];
        seg.forEach((n, i) => {
          a = seg.slice(0, i + 1).join('/');
          const p = a;
          crumbs.push({
            key: p,
            t: n,
            go: () =>
              this.open(
                /\.(rpf|ttpf)$/i.test(p)
                  ? {
                      a: p,
                      i: '',
                    }
                  : (() => {
                      const q = this.parent(p + '/x');
                      return q;
                    })(),
              ),
          });
        });
        (at.i ? at.i.split('/') : []).forEach((n, i, x) => {
          const p = x.slice(0, i + 1).join('/');
          crumbs.push({
            key: 'i' + p,
            t: n,
            go: () =>
              this.open({
                a: at.a,
                i: p,
              }),
          });
        });
      }
    } else
      crumbs.push({
        key: 't',
        t: T,
        own: true,
        go: () => {},
      });
    const mi = s.mi,
      mn: any = {};
    [
      ['archives', 'Archives'],
      ['types', 'File types'],
      ['changed', 'Changes'],
    ].forEach(([k]) => {
      mn[k] = {
        c: mi === k ? 'rw on' : 'rw',
        go: () => {
          this.setState({
            mi: k,
            mrows: null,
            q: '',
          });
          this.fill();
        },
      };
    });
    const ql = s.q.trim().toLowerCase(),
      M = (s.mrows || []).filter((x) => !ql || (x.path || x.name || '').toLowerCase().includes(ql)),
      most = Math.max(1, ...M.map((x) => (mi === 'types' ? x.entries : x.size) || 0)),
      pc = (x?: any) => Math.round((100 * x.named) / Math.max(1, x.entries)) + '% named',
      word: any = {
        added: 'New',
        removed: 'Gone',
        changed: 'Changed',
      };
    const wide = s.wide && !!s.sel,
      csv = (w?: any) => () =>
        A.do('rpf_csv', w)
          .then((x) => x && A.toast('List saved', x))
          .catch(() => {}),
      P = this.pv(),
      waitMi = T === 'Mining' && !s.mrows;
    return {
      tabsRef: this.tabsRef,
      lineRef: this.lineRef,
      tabKey: this.tabKey,
      tb,
      pk: gate ? 'gate' + T : wide ? 'wide' : T + (s.mine ? 'm' : '') + (world || stage ? 'w' : ''),
      st: {
        kind: T,
        q: s.q,
        game: info.root,
        quality: this.o.tex,
        show: (f) => this.show(f),
        files: () =>
          this.setState({
            files: true,
          }),
        shapes: () =>
          this.setState({
            files: false,
            sel: '',
            view: null,
          }),
      },
      w3: {
        to: s.to,
        q: this.o.tex,
        show: (f) => this.show(f),
        flat: () =>
          this.setState({
            flat: true,
          }),
        deep: () =>
          this.setState({
            flat: false,
            to: null,
          }),
      },
      root: () =>
        this.open({
          a: '',
          i: '',
        }),
      crumbs: crumbs.map((c) => ({
        ...c,
        nt: c.own ? undefined : '1',
      })),
      back: this.back,
      up: this.up,
      openA: () => A.quiet('open_folder', 'game'),
      read: () => this.read(),
      again: () =>
        A.ask(
          {
            t: 'Read everything again?',
            x: 'Nyxara already notices new and changed archives by itself. Do this only if something looks wrong.',
            yes: 'Read again',
          },
          () => this.read(true),
        ),
      rootName: info.root || 'Game folder',
      idx: {
        label: r ? (r.halt ? 'Stopping' : r.open ? 'Indexing' : 'Indexing, ' + Math.floor(r.p) + '%') : 'Index',
      },
      run: {
        on: !!r && !gate,
        t: r ? (r.halt ? 'Stopping' : reads(r) || 'Starting') : '',
        a: r && !r.open ? Math.floor(r.p) + '%' : '',
        w: sn.w,
        bar: sn.bar,
        stop: this.halt,
      },
      ph:
        T === 'Explorer'
          ? some && (at.a || at.i)
            ? 'Find in here'
            : 'Filter by name'
          : T === 'Text'
            ? 'Find a line of text'
            : T === 'Map'
              ? 'Filter map files'
              : 'Filter ' + T.toLowerCase(),
      q: s.q,
      onQ: (e) => this.search(e.target.value),
      help: () =>
        A.ask(
          {
            t: 'RPF Manager',
            x: 'Everything here comes from your own game files. Nyxara reads the archives once and remembers what is in them.\n\nThe game stores numbers instead of most names. Nyxara shows a name where it can be worked out, and the number where it can’t.\n\nNyxara never changes the game’s archives. What you edit becomes a mod of its own, which you can take out again.',
            info: true,
          },
          null,
        ),
      is: {
        gate,
        ex: !gate && T === 'Explorer' && !s.mine && !wide,
        mine: !gate && s.mine && !wide && !s.cmp,
        cmp: !gate && s.mine && !wide && !!s.cmp,
        world: !gate && world,
        stage: !gate && stage,
        tost: STAGES.includes(T),
        li: !gate && !wide && !world && !stage && T !== 'Explorer' && T !== 'Mining' && T !== 'Tools',
        side: T !== 'Text',
        tools: !gate && T === 'Tools',
        tl: {
          quality: this.o.tex,
          show: this.showTool || (this.showTool = (f) => this.show(f)),
        },
        tomap: T === 'Map',
        wide: !gate && wide,
        mi: !gate && T === 'Mining' && !wide,
      },
      sn,
      tree: this.rows(),
      mine: {
        c: s.mine ? 'rw on' : 'rw',
        n: s.changes.filter((x) => x.on).length || '',
        go: () => {
          this.keep();
          this.setState({
            tab: 'Explorer',
            mine: true,
            cmp: '',
            wide: false,
          });
          this.refresh();
        },
      },
      ak: at.a + '/' + at.i,
      ex: {
        has: true,
        wait: !L,
        list: !!L,
        at: at.a + '\n' + at.i + '\n' + s.q,
        name: (at.i || at.a).split('/').pop() || 'your game folder',
        groups: groups.map((g) => {
          const open = !s.shut[g.t];
          return {
            key: g.t,
            t: g.t,
            n: g.n.toLocaleString('en'),
            open,
            cv: open ? 'cv on' : 'cv',
            fold: open ? 'fold on' : 'fold',
            flip: flip(g.t),
            rows: open ? g.rows : [],
            make: g.make,
            more: open && g.raw > g.rows.length,
            all: () => {
              const mark = this.om;
              api('rpf_folder', at.a, at.i, s.q, g.rows.length < 20000 ? 20000 : g.rows.length * 4)
                .then(
                  (list) =>
                    mark === this.om &&
                    this.setState({
                      list,
                    }),
                )
                .catch(() => {});
            },
          };
        }),
        none: !!L && !groups.length,
        nt: L && L.bad ? L.bad : s.q ? 'Nothing here matches your filter.' : 'This folder is empty.',
      },
      cmp: {
        place: s.cmp,
        quality: A.o.tex,
        close: () =>
          this.setState({
            cmp: '',
          }),
      },
      my: {
        any: s.changes.length > 0,
        zero: !s.changes.length,
        rows: s.changes.map((x) => ({
          key: x.place,
          n: x.place,
          x: x.on ? x.s + ', changed' : x.s + ', still the same as in the game',
          same: !x.on,
          both: () =>
            this.setState({
              cmp: x.place,
            }),
          open: () => A.quiet('rpf_open_change', x.place),
          drop: () => A.quiet('rpf_drop', x.place).then(this.mineNow),
        })),
        wipe: () =>
          A.ask(
            {
              t: 'Throw your changes away?',
              x: plural(s.changes.length, 'file') + ' in your mod will be deleted. Installed mods and your game stay as they are.',
              yes: 'Throw away',
              danger: true,
            },
            () => A.quiet('rpf_drop', '').then(this.mineNow),
          ),
        put: () => {
          if (!s.changes.some((x) => x.on))
            return A.toast('Nothing has been changed yet', 'Save your changes in the files first.', {
              kind: 'warn',
            });
          A.ask(
            {
              t: 'Install your mod?',
              x: 'It gets its own folder beside the game. Your archives aren’t touched.',
              input: 'My archive mod',
              lab: 'Name',
              yes: 'Install',
            },
            (v) => {
              A.toast('Installing ' + v, 'This can take a minute', {
                id: 'am',
                load: true,
              });
              api('rpf_install', v)
                .then((w) => {
                  A.toast(v + ' is installed', w[0] || 'It works the next time you start the game.', {
                    id: 'am',
                  });
                  this.refresh();
                })
                .catch((why) => {
                  A.drop('am');
                  A.wrong(why);
                });
            },
          );
        },
        mods: (info.mods || []).map((x) => ({
          key: x.n,
          n: x.n,
          v: x.v,
          rm: () =>
            A.ask(
              {
                t: 'Uninstall ' + x.n + '?',
                x: 'The game uses its own files again.',
                yes: 'Uninstall',
                danger: true,
              },
              () =>
                A.quiet('rpf_remove', x.n).then(() => {
                  A.toast(x.n + ' uninstalled');
                  this.refresh();
                }),
            ),
        })),
        nomods: !(info.mods || []).length,
      },
      li: {
        t: T,
        n: li
          ? tx
            ? s.q || s.g
              ? files.length.toLocaleString('en') + (files.length >= s.count ? '+' : '')
              : (sum.texts || 0).toLocaleString('en')
            : li.n.toLocaleString('en')
          : '',
        csv: csv(tx ? 'text' : T.toLowerCase()),
        heads: (tx
          ? [
              ['Text', '56%', ''],
              ['Label', '26%', ''],
              ['Language', '18%', ''],
            ]
          : T === 'Audio'
            ? [
                ['Name', '38%', ''],
                ['Group', '26%', ''],
                ['Sounds', '11%', 'r'],
                ['Length', '12%', 'r'],
                ['Size', '13%', 'r'],
              ]
            : we
              ? [
                  ['Name', '46%', ''],
                  ['Class', '24%', ''],
                  ['Parts', '14%', 'r'],
                  ['Size', '16%', 'r'],
                ]
              : [
                  ['Name', '48%', ''],
                  [col, '32%', ''],
                  ['Size', '20%', 'r'],
                ]
        ).map(([t, w, c]) => ({
          key: t,
          t,
          w,
          c,
        })),
        at: T + '\n' + s.q + '\n' + s.g,
        rows: files,
        make: (f) =>
          tx
            ? {
                key: f.path,
                n: f.x,
                c: f.path === s.sel ? 'on' : '',
                go: () => {
                  this.setState({
                    sel: '',
                    file: null,
                  });
                  A.ask(
                    {
                      t: f.n,
                      x:
                        f.x +
                        '\n\n' +
                        f.g +
                        '\n' +
                        f.in +
                        (f.k ? '\n\n' + f.k + (f.k === 1 ? ' other label says the same.' : ' other labels say the same.') : ''),
                      yes: 'Copy text',
                      no: 'Close',
                    },
                    () => A.copy(f.x, 'Copied'),
                  );
                },
                cells: [
                  {
                    ...cell(f.k ? f.n + '  +' + f.k : f.n, 'mono'),
                    nt: '1',
                  },
                  cell(f.g, ''),
                ],
              }
            : {
                key: f.path,
                n: f.title || f.n,
                c: f.path === s.sel ? 'on' : '',
                go: () =>
                  f.i === 'rp'
                    ? this.open({
                        a: f.path,
                        i: '',
                      })
                    : this.look(f),
                cells:
                  T === 'Audio'
                    ? [
                        cell(f.g, ''),
                        {
                          ...cell((s.lens[f.path] || [''])[0], 'mono r'),
                          key: 'n',
                        },
                        {
                          ...cell(s.lens[f.path] ? (s.lens[f.path][1] === null ? '' : clockOf(s.lens[f.path][1])) : '', 'mono r'),
                          key: 'l',
                        },
                        {
                          ...cell(f.s, 'mono r'),
                          key: 's',
                        },
                      ]
                    : we
                      ? [cell(f.g, ''), cell(f.parts || '', 'mono r'), cell(f.s, 'mono r')]
                      : [cell(f.g, ''), cell(f.s, 'mono r')],
              },
        more: !!li && (tx ? files.length >= s.count : li.n > files.length),
        all: () => {
          this.setState({
            count: s.count * 4,
          });
          this.fill();
        },
      },
      none:
        T === 'Mining'
          ? waitMi
            ? 'Adding it up'
            : M.length
              ? ''
              : mi === 'changed'
                ? 'Nothing has changed since the game was first read. After a game update, new and changed files are listed here.'
                : 'Nothing here matches your filter.'
          : !li
            ? 'Opening the list'
            : files.length
              ? ''
              : s.q || s.g
                ? 'Nothing here matches your filter.'
                : r
                  ? 'Nothing has been found yet. This list fills while your game is read.'
                  : 'Your game has no files of this kind that Nyxara can name.',
      dd: {
        on: s.menu,
        flip: () =>
          this.setState({
            menu: !s.menu,
          }),
        c: 'mu' + (s.menu ? ' on' : ''),
        label: s.g || (tx ? 'All languages' : 'Everything'),
        items: [['', '']].concat(gs as any).map(([t, n]) => ({
          key: t,
          t: (t || (tx ? 'All languages' : 'Everything')) + (n ? ', ' + Number(n).toLocaleString('en') : ''),
          on: s.g === t,
          go: () => {
            this.setState({
              g: t,
              menu: false,
              li: null,
              count: 400,
            });
            this.fill();
          },
        })),
      },
      pv: P,
      mn,
      gv: info.version ? 'Game version ' + info.version : 'Game version not listed',
      mi: {
        t: {
          archives: 'Archives',
          types: 'File types',
          changed: 'Changes',
        }[mi],
        no: !M.length,
        csv: csv(mi),
        sum:
          mi === 'archives'
            ? [
                {
                  key: 1,
                  n: (sum.archives || 0).toLocaleString('en'),
                  t: 'read',
                },
                {
                  key: 2,
                  n: (sum.files || 0).toLocaleString('en'),
                  t: 'files',
                },
              ]
            : [],
        rows: M.slice(0, 1500).map((x, key) =>
          mi === 'changed'
            ? {
                key,
                n: x.path,
                s: (word[x.change] || x.change) + (x.before !== x.after ? ', ' + x.before + ' → ' + x.after : ''),
                r: '',
                w: '0%',
                x: '',
              }
            : {
                key,
                n: mi === 'types' ? x.name + (x.type ? ' .' + x.type : '') : x.path,
                s: x.z,
                r: plural(x.entries, 'file') + ', ' + pc(x),
                w: (100 * ((mi === 'types' ? x.entries : x.size) || 0)) / most + '%',
                x: x.note || (mi === 'archives' && INSIDE[x.path.split('/').pop().toLowerCase()]) || '',
              },
        ),
      },
      err: s.err,
      noErr: () =>
        this.setState({
          err: '',
        }),
      known: some
        ? plural(sum.archives || 0, 'archive') +
          ' read, ' +
          plural(sum.names || 0, 'name') +
          (sum.unread ? ', ' + sum.unread + ' couldn’t be read' : '')
        : info.game
          ? 'Not read yet'
          : '',
      foot: world || stage ? '' : L && T === 'Explorer' ? plural(L.n, 'item') : li ? plural(tx ? files.length : li.n, 'item') : '',
    };
  }
}
