import Lenis from 'lenis';
import { Component, Fragment } from 'react';
import { api } from './lib/api';
import { artOf, bytes, ease, plural } from './lib/page';
import { Speaker } from './lib/words';
import { PAGE } from './pages';
import { ToolsOf } from './viewer/tools';
import { VIEWS } from './views';
import { Install } from './views/Install';
import { Over } from './views/Over';
import { Rail } from './views/Rail';
import { Side } from './views/Side';
import { Symbols } from './views/Symbols';
import { Welcome } from './views/Welcome';

/* The beginning of release notes as plain text: they are written for GitHub, with pictures, links and bold words. */
const readable = (notes: string, most = 900) => {
  const text = notes
    .replace(/\r/g, '')
    .replace(/<!--[\s\S]*?-->|<\/?[a-z][^>]*>|!\[[^\]]*\]\([^)]*\)/gi, '')
    .replace(/\[([^\]]+)\]\([^)]*\)/g, '$1')
    .replace(/\*\*|`/g, '')
    .replace(/(^|[\s(])\*(\S[^*\n]*)\*/gm, '$1$2')
    .replace(/^[ \t]*#+[ \t]+/gm, '')
    .replace(/[ \t]+$/gm, '')
    .replace(/\n{3,}/g, '\n\n')
    .trim();
  if (text.length <= most) return text;
  const start = text.slice(0, most),
    end = start.lastIndexOf('\n');
  return start.slice(0, end > most / 3 ? end : most).trim() + '\n…';
};

/* The window: what every page shares. The program tells how everything is (state), the pages only show it and ask for changes. */
export class App extends Component<any, any> {
  [key: string]: any;
  declare state: any;
  constructor(p?: any) {
    super(p);
    this.state = {
      s: p.first.state,
      page: '',
      k: {
        t: [0, 1, 2, 3, 4].map((i) => ({
          slot: i,
          on: false,
          ord: i,
          t: '',
          x: '',
          kind: '',
        })),
        ask: null,
        out: false,
        ins: null,
        insOut: false,
        v: '',
        menu: '',
        dep: false,
        uc: false,
        hot: false,
      },
    };
    this.first = p.first;
    this.tm = {};
    this.seq = 0;
    this.lenis = null;
    this.fd = new WeakMap();
    this.pages = {};
    this.windows = p.first.windows;
    this.jobs = new Map(p.first.state.jobs.map((j) => [j.id, j]));
    const o = this.state.s.options,
      g = this.state.s.game;
    this.state.page = o.disc || !o.agreed ? 'welcome' : g.ready || g.mods ? 'library' : 'folders';
  }
  get o() {
    return this.state.s.options;
  }
  page(name?: any) {
    return this.pages[name] || (this.pages[name] = new PAGE[name](this));
  }
  draw = () => {
    if (this.alive && !this.drawing) {
      this.drawing = true;
      Promise.resolve().then(() => {
        this.drawing = false;
        if (this.alive) this.forceUpdate();
      });
    }
  };

  /* ---- life ---- */
  componentDidMount() {
    this.alive = true;
    document.addEventListener('keydown', this.keys);
    document.addEventListener('pointerdown', this.away);
    document.addEventListener('click', this.links, true);
    document.addEventListener('mousedown', this.grip);
    document.addEventListener('dblclick', this.grip);
    window.addEventListener('focus', this.back);
    [
      'state',
      'toast',
      'job',
      'done',
      'placed',
      'failed',
      'closed',
      'busy',
      'shop',
      'entry',
      'log',
      'search',
      'reading',
      'collecting',
      'drag',
      'dropped',
      'window',
    ].forEach((n) => api.on(n, (d) => this['on_' + n](d)));
    this.enter();
    this.after();
    this.booted = true;
    this.paint();
  }
  componentDidUpdate(_?: any, was?: any) {
    const a = this.state.k.ask;
    if (a !== this.lastAsk) {
      if (a && !this.lastAsk) this.prevF = document.activeElement;
      this.lastAsk = a;
      if (a) {
        const f =
          this.askEl &&
          (this.askEl.querySelector('input') || this.askEl.querySelector('[data-f="2"]') || this.askEl.querySelector('[data-f]'));
        if (f) f.focus();
      } else if (this.prevF && this.prevF.isConnected)
        this.prevF.focus({
          preventScroll: true,
        });
    }
    if (was.page !== this.state.page) {
      const p = this.pages[was.page];
      if (p && p.unmount) p.unmount();
      this.enter();
    }
    this.after();
    const p = this.page(this.state.page);
    if (p.updated) p.updated();
    if (was.s.options !== this.state.s.options) this.paint();
  }
  enter() {
    const p = this.page(this.state.page);
    if (p.mount) p.mount();
  }
  paint() {
    const c = getComputedStyle(this.rootEl.parentNode).getPropertyValue('--bg').trim();
    setTimeout(() => {
      const el = document.createElement('canvas').getContext('2d');
      const d = (this.rootEl && getComputedStyle(this.rootEl.parentNode).getPropertyValue('--bg').trim()) || c;
      el.fillStyle = d;
      el.fillRect(0, 0, 1, 1);
      const q = el.getImageData(0, 0, 1, 1).data;
      api('window', 'colour', '#' + [q[0], q[1], q[2]].map((x) => x.toString(16).padStart(2, '0')).join(''));
    }, 700);
  }
  go = (page?: any, then?: any) => {
    if (page === 'library' || PAGE[page]) {
      this.setK({
        menu: '',
      });
      this.setState(
        {
          page,
        },
        then,
      );
    }
  };
  links = (e?: any) => {
    const a = e.target.closest && e.target.closest('a[href]');
    if (!a) return;
    e.preventDefault();
    const to = a.getAttribute('href');
    if (to === '#discord' || to === '#github') return this.do('open_link', this.first.links[to.slice(1)]);
    if (a.dataset.save || to[0] !== '#') return;
    if (this.state.k.ins) this.hideIns();
    this.go(to.slice(1));
  };
  /* The top of every page moves the window, as a title bar does. */
  grip = (e?: any) => {
    if (e.button || e.clientY > 62 * (this.zoom || 1) || this.state.k.ask || this.state.k.ins) return;
    if (e.target.closest('button,a,input,label,nav,aside nav,[role=tablist],[data-mn],.mu,canvas')) return;
    api('window', e.type === 'dblclick' ? 'max' : 'drag').catch(() => {});
  };
  back = () => {
    api('sync_edits')
      .then((c) => c.length && this.toast('Your changes are saved', 'Deploy to use them in the game.'))
      .catch(() => {});
  };

  /* ---- what the program says ---- */
  on_state(s?: any) {
    this.setState({
      s,
    });
  }
  on_toast(d?: any) {
    this.toast(d.t, d.x, {
      kind: d.kind,
    });
  }
  on_busy(d?: any) {
    this.setK({
      dep: d.on,
    });
  }
  on_job(j?: any) {
    if (j.state === 'gone') this.jobs.delete(j.id);
    else
      this.jobs.set(j.id, {
        ...this.jobs.get(j.id),
        ...j,
      });
    const i = this.state.k.ins;
    if (j.state === 'gone' && i && i.job === j.id && !i.done) this.hideIns();
    if (j.state === 'choice') this.askChoice(j);
    if (j.state === 'ask') this.askFile(j);
    this.draw();
  }
  on_done(d?: any) {
    this.jobs.delete(d.id);
    const i = this.state.k.ins,
      seen = i && i.job === d.id && !this.state.k.insOut;
    if (seen)
      this.setK((k) => ({
        ins: {
          ...k.ins,
          done: true,
          mid: d.mid,
          res: d,
        },
      }));
    if (d.mid && !d.package) {
      const p = this.page('library');
      p.setState({
        sel: d.mid,
        tab: 'All',
        q: '',
        cat: '',
      });
    }
    if (d.package) {
      if (!seen) this.toast(d.n + ' is installed', d.x || 'It changes files inside the game’s archives. You find it in the RPF Manager.');
    } else if (d.risky && d.risky.length)
      this.ask(
        {
          t: 'Check these files first',
          x: 'The safety check found something in ' + d.n + '. This can be harmless.',
          rows: d.risky.map((r) => ({
            n: r.n,
            w: r.w,
          })),
          yes: 'Put it into the game',
          no: 'Turn it off',
          danger: true,
          noFn: () => this.turn(d.mid, false),
        },
        () => this.do('place', d.mid),
      );
    else if (!seen && !d.place)
      this.toast(
        d.n + (d.new ? ' is installed' : ' is updated'),
        d.on
          ? this.state.s.game.able
            ? 'Deploy to use it in the game.'
            : 'Choose your game folder, then deploy.'
          : d.new
            ? ''
            : 'This mod is switched off.',
      );
    if (d.clash)
      this.toast(plural(d.clash, 'file') + ' shared with another mod', 'Open Conflicts to choose which version is used.', {
        kind: 'warn',
      });
    this.tick();
    this.draw();
  }
  on_placed(d?: any) {
    this.setK((k) =>
      k.ins && k.ins.mid === d.mid
        ? {
            ins: {
              ...k.ins,
              put: d,
            },
          }
        : {},
    );
    if (d.ok) {
      if (!this.state.k.ins) this.toast(d.n + ' is ready', 'Every file is in place, checked.');
      return;
    }
    if (d.waits) {
      if (!this.state.k.ins) this.toast('Getting ' + d.waits, d.n + ' needs it. Nyxara installs it by itself.');
      return;
    }
    this.needs(d);
  }
  needs(d?: any) {
    const q = {
      hook: ['Get ViceHook', 'Get ViceHook from its GitHub page and install it now?'],
      vise: ['Get VISE', 'Get VISE from its GitHub page and install it now?'],
      starter: ['Get it', 'Get it from ViceHook’s GitHub page now?'],
      runner: ['Choose it', 'Choose that program now?'],
      runtime: ['Get it', 'Open Microsoft’s download for it?'],
    }[d.fix];
    if (q)
      this.ask(
        {
          t: d.n + ' needs something else',
          x: d.x + '\n\n' + q[1],
          yes: q[0],
          no: 'Not now',
        },
        () => this.do('fix', d.fix),
      );
    else if (d.fix === 'folder')
      this.ask(
        {
          t: 'Check your folders',
          x: d.x,
          yes: 'Open folders',
          no: 'Not now',
        },
        () => this.go('folders'),
      );
    else
      this.toast(d.n, d.x, {
        kind: 'warn',
      });
  }
  on_failed(d?: any) {
    this.jobs.delete(d.id);
    const i = this.state.k.ins;
    if (i && i.job === d.id) this.hideIns();
    this.draw();
    const row = d.key && this.entry(d.key);
    this.ask(
      {
        t: d.n + ' wasn’t installed',
        x: d.x,
        yes: row ? 'Open its page' : 'OK',
        info: !row,
        no: 'Close',
      },
      row ? () => this.do('open_site', d.key) : null,
    );
  }
  on_closed(d?: any) {
    if (d.bisect) return this.askBroken();
    if (d.t)
      this.ask(
        {
          t: d.t,
          x: d.x,
          yes: d.clean ? 'Show details' : 'Start without mods',
          alt: d.clean ? '' : 'Show details',
          altFn: () => this.go('logs', () => this.page('logs').look()),
          no: 'Close',
        },
        () => (d.clean ? this.go('logs', () => this.page('logs').look()) : this.launch(false)),
      );
    else this.toast('The game was closed');
  }
  on_shop(d?: any) {
    this.page('browse').list(d);
  }
  on_entry(d?: any) {
    this.page('browse').row(d);
  }
  on_log(d?: any) {
    const l = this.first.log;
    if (d.clear) l[d.list] = [];
    else {
      l[d.list] = l[d.list].concat(d.lines);
      if (l[d.list].length > 3000) l[d.list] = l[d.list].slice(-3000);
    }
    if (this.state.page === 'logs') this.draw();
  }
  on_search(d?: any) {
    this.page('folders').searching(d);
  }
  on_reading(d?: any) {
    this.page('rpf').reading(d);
  }
  on_collecting(d?: any) {
    if (ToolsOf.now) ToolsOf.now.set({ part: d.p });
  }
  on_drag(d?: any) {
    if (this.state.k.hot !== d.on)
      this.setK({
        hot: d.on,
      });
  }
  on_dropped(list?: any) {
    const p = this.state.page;
    if (p === 'welcome' || this.state.k.ask) return;
    if (p === 'folders' || (p === 'game' && list[0].dir)) return this.page('folders').dropped(list, p);
    this.bring(list.map((x) => x.path));
  }
  on_window(d?: any) {
    this.setState({
      big: d.big,
    });
  }

  /* Ask the program for something. What goes wrong is told, never swallowed. */
  do = (name?: any, ...args) =>
    api(name, ...args).catch((why) => {
      this.wrong(why);
      throw why;
    });
  quiet = (name?: any, ...args) => this.do(name, ...args).catch(() => undefined);
  wrong = (why?: any) => {
    why = String(why);
    if (/administrator/i.test(why) && this.windows)
      return this.ask(
        {
          t: 'Windows protects this folder',
          x: why,
          yes: 'Restart as administrator',
          no: 'Close',
        },
        () => this.quiet('window', 'admin'),
      );
    if (why.length > 140 || why.includes('\n'))
      this.ask(
        {
          t: 'That didn’t work',
          x: why,
          info: true,
        },
        null,
      );
    else
      this.toast('That didn’t work', why, {
        kind: 'warn',
      });
  };

  /* ---- looks ---- */
  /* Puts everything on screen into the chosen language. Names of mods, profiles and files carry data-nt and stay. */
  tongue = (root?: any) => {
    const lang = this.o.lang;
    if (!this.sp) {
      if (lang === 'English') return;
      this.was = new WeakMap();
    }
    if (!this.sp || this.sp.lang !== lang) {
      this.sp = new Speaker(lang);
      this.sp.lang = lang;
      document.documentElement.lang = this.sp.code;
    }
    const s = this.state.s,
      own = new Set(s ? s.mods.concat(s.profiles || []).map((x) => x.n) : []);
    const turn = (n?: any, key?: any, now?: any, put?: any) => {
      if (!now || (own.has(now.trim()) && !this.sp.same.has(now.trim()))) return;
      let w = this.was.get(n);
      const old = w && w[key],
        o = old && old.t === now ? old.o : now,
        t = this.sp.say(o);
      if (t !== now) put(t);
      if (!w) this.was.set(n, (w = {}));
      w[key] = {
        o,
        t,
      };
    };
    const w = document.createTreeWalker(root, 5, {
      acceptNode: (n: any) => (n.nodeType === 1 && (n.hasAttribute('data-nt') || /^(style|script|pre)$/i.test(n.nodeName)) ? 2 : 1),
    });
    let n;
    while ((n = w.nextNode())) {
      if (n.nodeType === 3) {
        const m = n;
        turn(m, 't', m.nodeValue, (t) => {
          m.nodeValue = t;
        });
      } else
        for (const a of ['placeholder', 'aria-label', 'title'])
          if (n.hasAttribute(a)) {
            const m = n;
            turn(m, a, m.getAttribute(a), (t) => m.setAttribute(a, t));
          }
    }
  };
  still = () => this.o.mot || matchMedia('(prefers-reduced-motion: reduce)').matches;
  after = () => {
    const r = this.rootEl;
    if (!r) return;
    this.tongue(r.parentNode);
    const st = this.still();
    r.querySelectorAll('[data-fade]').forEach((el) => {
      const v = el.dataset.fade,
        p = this.fd.get(el);
      if (p !== v && !st && (p !== undefined || this.booted))
        el.animate(
          [
            {
              opacity: 0,
              transform: 'translateY(10px)',
            },
            {
              opacity: 1,
              transform: 'none',
            },
          ],
          {
            duration: 460,
            easing: ease,
          },
        );
      this.fd.set(el, v);
    });
    this.glide();
  };
  edge = (el?: any) => {
    const b = el.scrollHeight - el.clientHeight - el.scrollTop,
      t = el.scrollTop;
    el.style.setProperty('--fb', b > 2 ? Math.min(46, b) + 'px' : '0px');
    el.style.setProperty('--ft', t > 2 && !el.querySelector('thead') ? Math.min(34, t) + 'px' : '0px');
  };
  /* Smooth scrolling with Lenis: one for the window, which also glides every list, menu and dialog inside it. The switch in
     Settings decides, so it also runs where Windows has its own animations turned off. */
  glide = () => {
    const on = !!this.o.smooth && !this.o.mot;
    document.documentElement.classList.toggle('gliding', on);
    if (on && !this.lenis)
      this.lenis = new Lenis({
        wrapper: window,
        content: document.documentElement,
        autoRaf: true,
        anchors: false,
        allowNestedScroll: 'smooth',
        naiveDimensions: true,
        stopInertiaOnNavigate: true,
        respectReducedMotion: false,
        lerp: 0.09,
        wheelMultiplier: 1.05,
        prevent: (n) => n.nodeName === 'CANVAS' || n.nodeName === 'SELECT',
      });
    if (!on && this.lenis) {
      this.lenis.destroy();
      this.lenis = null;
    }
    this.rootEl.querySelectorAll('.sc').forEach((el) => {
      if (!el.dataset.edge) {
        el.dataset.edge = '1';
        el.addEventListener('scroll', () => this.edge(el), {
          passive: true,
        });
        new ResizeObserver(() => this.edge(el)).observe(el);
      }
      this.edge(el);
    });
  };
  tick = () => {
    if (!this.o.snd) return;
    try {
      const a = this.ac || (this.ac = new AudioContext()),
        o = a.createOscillator(),
        g = a.createGain(),
        t = a.currentTime;
      o.frequency.setValueAtTime(880, t);
      o.frequency.exponentialRampToValueAtTime(1320, t + 0.05);
      g.gain.setValueAtTime(0.0001, t);
      g.gain.exponentialRampToValueAtTime(0.05, t + 0.01);
      g.gain.exponentialRampToValueAtTime(0.0001, t + 0.14);
      o.connect(g).connect(a.destination);
      o.start(t);
      o.stop(t + 0.16);
    } catch (e) {
      /* no sound device */
    }
  };

  /* ---- keys, menus, messages, questions ---- */
  keys = (e?: any) => {
    const k = this.state.k;
    if (e.key === 'Escape') {
      if (k.ask) this.shut();
      else if (k.ins) this.hideIns();
      else if (k.menu)
        this.setK({
          menu: '',
        });
    } else if (e.key === 'Tab' && (k.ask ? this.askEl : k.ins && this.insEl)) {
      const f = [...(k.ask ? this.askEl : this.insEl).querySelectorAll('button:not(:disabled),input,a[href]')].filter(
          (x) => x.offsetParent && getComputedStyle(x).visibility !== 'hidden',
        ),
        i = f.indexOf(document.activeElement);
      if (!f.length) return;
      if (i < 0 || (e.shiftKey ? i === 0 : i === f.length - 1)) {
        e.preventDefault();
        f[e.shiftKey ? f.length - 1 : 0].focus();
      }
    } else if (!k.ask && !k.ins) {
      const p = this.page(this.state.page);
      if (p.onKey) p.onKey(e);
    }
  };
  away = (e?: any) => {
    if (this.state.k.menu && !e.composedPath().some((n) => n.dataset && n.dataset.mn))
      this.setK({
        menu: '',
      });
  };
  setK = (o?: any) =>
    this.setState((s) => ({
      k: {
        ...s.k,
        ...(typeof o === 'function' ? o(s.k) : o),
      },
    }));
  later = (key?: any, fn?: any, ms?: any) => {
    clearTimeout(this.tm[key]);
    this.tm[key] = setTimeout(fn, ms);
  };
  toast = (t?: any, x?: any, o?: any) => {
    o = o || {};
    if (!this.o.pop && !o.load && o.kind !== 'warn' && !o.undo) {
      if (o.id) this.drop(o.id);
      return;
    }
    const id = o.id || 'n' + ++this.seq,
      ms =
        (o.undo ? 7000 : 4800) *
        ({
          Short: 0.6,
          Long: 2,
        }[this.o.tlen] || 1),
      ord = ++this.seq;
    this.setK((k) => {
      const live = k.t.filter((q) => q.on && q.id !== id).sort((a, b) => a.ord - b.ord),
        old = live.length > 2 ? live[0].slot : -1,
        same = k.t.find((q) => q.on && q.id === id),
        slot = same ? same.slot : k.t.filter((q) => !q.on).sort((a, b) => a.ord - b.ord)[0].slot;
      return {
        t: k.t.map((q) =>
          q.slot === slot
            ? {
                slot,
                on: true,
                ord: same ? q.ord : ord,
                id,
                t,
                x: x || '',
                kind: o.load ? 'load' : o.kind || 'ok',
                undo: o.undo || null,
              }
            : {
                ...q,
                on: q.on && q.slot !== old,
                undo: o.undo ? null : q.undo,
              },
        ),
      };
    });
    if (o.load) clearTimeout(this.tm['t' + id]);
    else this.arm(id, ms);
  };
  arm = (id?: any, ms?: any) => this.later('t' + id, () => this.drop(id), ms);
  drop = (id?: any) =>
    this.setK((k) => ({
      t: k.t.map((q) =>
        q.id === id
          ? {
              ...q,
              on: false,
            }
          : q,
      ),
    }));
  ask = (o?: any, fn?: any) => {
    clearTimeout(this.tm.ask);
    this.setK({
      ask: {
        ...o,
        fn,
      },
      out: false,
      v: o.input || (o.opts ? o.opts[0] : ''),
      many: [],
      menu: '',
    });
  };
  shut = (kept?: any) => {
    const a = this.state.k.ask;
    if (this.state.k.out || !a) return;
    this.setK({
      out: true,
    });
    if (kept !== true && a.noFn) a.noFn();
    this.later(
      'ask',
      () =>
        this.setK((k) =>
          k.out
            ? {
                ask: null,
                out: false,
              }
            : {},
        ),
      340,
    );
  };
  /* Something was saved: where it is now, to copy or to open. */
  saved = (d?: any) => {
    if (d && d.path)
      this.ask(
        {
          t: 'Saved',
          x: d.n > 1 ? plural(d.n, 'file') + ' are in this folder.' : 'This is where it is now.',
          code: d.path,
          yes: 'Copy path',
          alt: 'Open folder',
          altFn: () => this.quiet('show_saved', d.path),
          no: 'Close',
        },
        () => this.copy(d.path, 'Path copied'),
      );
  };
  copy = (text?: any, t?: any) => this.quiet('copy', text).then(() => this.toast(t));

  /* ---- mods ---- */
  mod = (id?: any) => this.state.s.mods.find((m) => m.id === id);
  entries = () =>
    this.state.s.mods.map((m) => ({
      id: m.id,
      on: m.on,
    }));
  edit = (entries?: any, t?: any, x?: any) => {
    const old = this.entries();
    this.setState((s) => ({
      s: {
        ...s.s,
        mods: entries.map((e, i) => ({
          ...s.s.mods.find((m) => m.id === e.id),
          on: e.on,
          o: i + 1,
        })),
      },
    }));
    return this.do('set_mods', entries)
      .then(() =>
        this.toast(t, x, {
          undo: () => this.do('set_mods', old).then(() => this.toast('Change undone', t)),
        }),
      )
      .catch(() => {});
  };
  turn = (id?: any, to?: any) => {
    const m = this.mod(id);
    if (!m) return;
    const on = to === undefined ? !m.on : to,
      go = () =>
        this.edit(
          this.entries().map((e) =>
            e.id === id
              ? {
                  ...e,
                  on,
                }
              : e,
          ),
          m.n + (on ? ' is on' : ' is off'),
          'Deploy to use this in the game.',
        );
    if (on === m.on) return;
    const need = !on && this.state.s.mods.filter((q) => q.on && q.need.includes(id));
    if (need && need.length)
      return this.ask(
        {
          t: 'Turn off ' + m.n + '?',
          x: need.map((q) => q.n).join(', ') + (need.length === 1 ? ' needs' : ' need') + ' it to work.',
          yes: 'Turn off',
          danger: true,
        },
        go,
      );
    go();
  };
  gone = (ids?: any) => {
    const list = ids.map(this.mod).filter(Boolean),
      one = list.length === 1,
      old = this.entries();
    this.ask(
      {
        t: one ? 'Uninstall ' + list[0].n + '?' : 'Remove all ' + plural(list.length, 'mod') + '?',
        x:
          'This deletes ' +
          (one ? 'the mod and its settings' : 'every mod and its settings') +
          ' from all your profiles. Your saves aren’t touched.',
        yes: one ? 'Uninstall' : 'Remove all',
        danger: true,
      },
      () =>
        this.quiet('remove_mods', ids).then(() =>
          this.toast(
            one ? list[0].n + ' uninstalled' : 'All mods removed',
            list.some((m) => m.in) ? 'Deploy to take ' + (one ? 'it' : 'them') + ' out of the game.' : '',
            {
              undo: () => this.do('restore_mods', old).then(() => this.toast('Back in your list')),
            },
          ),
        ),
    );
  };
  deploy = (then?: any) => {
    const s = this.state.s,
      n = s.pending.length;
    if (this.state.k.dep) return;
    if (!s.game.able)
      return this.ask(
        {
          t: 'Where is your game?',
          x: 'Nyxara puts mods into the game once it knows your game folder. Your mods are kept until then.',
          yes: 'Choose folders',
        },
        () => this.go('folders'),
      );
    if (s.game.running)
      return this.toast('Close the game first', '', {
        kind: 'warn',
      });
    if (!n) return this.toast('Nothing to deploy', 'The game already matches this profile.');
    const open = s.conflicts.filter((c) => c.state === 'open'),
      run = () =>
        this.do('deploy')
          .then((r) => {
            if (r.need === 'fix')
              return this.ask(
                {
                  t: 'This has to be fixed first',
                  x: r.x,
                  yes: 'Show the mod',
                  no: 'Close',
                },
                () => {
                  this.page('library').setState({
                    sel: r.mod,
                    tab: 'All',
                    q: '',
                    cat: '',
                  });
                  this.go('library');
                },
              );
            this.tick();
            if (r.x && !then)
              return this.needs({
                n: r.t,
                x: r.x,
                fix: r.fix,
              });
            this.toast(
              plural(n, 'change') + ' deployed',
              'Files that were replaced are kept, so you can go back.',
              r.undo
                ? {
                    undo: () => this.do('undo_deploy').then(() => this.toast('Back to how it was before', 'The last deploy was undone.')),
                  }
                : {},
            );
            if (then) then();
          })
          .catch(() => {});
    if (then) return run();
    this.ask(
      {
        t: 'Deploy ' + plural(n, 'change') + '?',
        x:
          'Nyxara keeps a copy of every game file it replaces. Your saves aren’t touched.' +
          (open.length ? '\n\n' + open[0].n + ' is still in conflict. The mod that loads later wins.' : ''),
        yes: 'Deploy',
        rows: this.rows(),
      },
      run,
    );
  };
  rows = () => {
    const p = this.state.s.pending;
    return p.length > 4
      ? p.slice(0, 3).concat({
          n: 'And ' + (p.length - 3) + ' more',
          w: '',
        })
      : p;
  };

  /* ---- the game ---- */
  launch = (mods?: any) => {
    const s = this.state.s,
      g = s.game,
      n = s.pending.length;
    this.setK({
      menu: '',
    });
    if (g.starting) return;
    if (g.running)
      return this.ask(
        {
          t: 'Stop the game?',
          x: 'Anything you haven’t saved in the game will be lost.',
          yes: 'Stop game',
          danger: true,
        },
        () => this.quiet('stop_game'),
      );
    const go = (sure?: any) => {
      this.toast('Starting Grand Theft Auto VI', mods ? 'Checking your mods' : 'Without mods', {
        id: 'go',
        load: true,
      });
      api('launch', !mods, sure === true)
        .then((r) => {
          if (r.need) this.drop('go');
          if (r.need === 'game')
            this.ask(
              {
                t: 'Where is your game?',
                x: 'Choose your game folder first.',
                yes: 'Choose folders',
              },
              () => this.go('folders'),
            );
          else if (r.need === 'runner')
            this.ask(
              {
                t: 'Which program runs your game?',
                x: 'Your game file is made for the Xbox, so Windows can’t start it by itself. Choose the program you use to run it, such as Foxhound.exe, victory.exe, darner.exe, larp.exe or vodka.exe.',
                yes: 'Choose it',
                alt: 'Find it for me',
                altFn: () => this.go('folders', () => this.page('folders').search()),
              },
              () => this.quiet('choose_runner').then((ok) => ok && this.launch(mods)),
            );
          else if (r.need === 'check')
            this.ask(
              {
                t: r.stop ? 'The game can’t start yet' : 'Before you play',
                x: r.rows.join('\n'),
                yes: r.stop ? 'OK' : 'Start anyway',
                info: r.stop,
                danger: !r.stop,
              },
              r.stop ? null : () => go(true),
            );
          else if (r.on) {
            this.toast('The game is running', mods && r.n ? plural(r.n, 'mod') + ' loaded' : 'No mods loaded', {
              id: 'go',
            });
            if (this.o.close) setTimeout(() => api('window', 'away'), 1500);
          } else this.drop('go');
        })
        .catch((why) => {
          this.drop('go');
          this.wrong(why);
        });
    };
    if (mods && n && g.ready)
      return this.ask(
        {
          t: 'Deploy before launching?',
          x: (n === 1 ? 'This change isn' : 'These changes aren') + '’t in the game yet.',
          rows: this.rows(),
          yes: 'Deploy and launch',
          alt: 'Launch without ' + (n === 1 ? 'it' : 'them'),
          altFn: () => go(),
        },
        () => this.deploy(go),
      );
    go();
  };
  askBroken = () =>
    this.ask(
      {
        t: 'Was the problem still there?',
        x:
          'Nyxara is looking for the mod that causes it. ' +
          (this.state.s.bisect
            ? plural(this.state.s.bisect.left, 'mod') + (this.state.s.bisect.left === 1 ? ' is' : ' are') + ' still possible.'
            : ''),
        yes: 'Yes, still broken',
        alt: 'No, it worked',
        altFn: () => this.broken('good'),
        no: 'Stop searching',
        noFn: () => this.broken('stop'),
      },
      () => this.broken('bad'),
    );
  broken = (a?: any) =>
    this.quiet('find_broken', a).then((r) => {
      if (!r) return;
      if (a === 'stop') return this.toast('Stopped', 'Your mods are as they were.');
      if (r.done)
        return this.ask(
          {
            t: r.n ? r.n + ' is the likely cause' : 'No single mod causes this',
            x: r.n
              ? 'Your setup is back as it was. Switch that mod off, or look for an update.'
              : 'Two of your mods may not work together. Your setup is back as it was.',
            info: true,
          },
          null,
        );
      const b = this.state.s.bisect;
      this.ask(
        {
          t: 'Try it now',
          x:
            'Half of your mods are on' +
            (b ? ': ' + b.testing.slice(0, 6).join(', ') : '') +
            '.\n\nStart the game, try what went wrong before, then close it. Nyxara asks what happened.',
          yes: 'Start the game',
          no: 'Later',
        },
        () => this.launch(true),
      );
    });

  /* ---- adding and installing ---- */
  entry = (key?: any) => this.page('browse').map.get(key);
  add = () => this.quiet('pick_files').then((f) => f && f.length && this.bring(f));
  bring = (paths?: any) => {
    if (paths.length === 1) return this.reviewFile(paths[0]);
    this.toast('Installing ' + plural(paths.length, 'mod'), 'Each one is checked first.');
    paths.forEach((p) => this.quiet('install_file', p));
  };
  reviewFile = (path?: any, choice?: any) => {
    const name = path.split(/[\\/]/).pop();
    this.toast('Checking ' + name, 'Looking for conflicts', {
      id: 'add',
      load: true,
    });
    this.do('inspect', path, choice || null)
      .then((r) => {
        this.drop('add');
        if (r.options) return this.pickOptions(r.n, r.options, r.single, (c) => this.reviewFile(path, c));
        this.review({
          file: r,
          path,
          choice: choice || null,
          act: {},
        });
      })
      .catch(() => this.drop('add'));
  };
  pickOptions = (n?: any, opts?: any, single?: any, fn?: any) =>
    this.ask(
      {
        t: 'Which version of ' + n + '?',
        x: single ? 'These versions replace each other, so choose one.' : 'Choose what you want to install.',
        opts,
        many: !single,
        yes: 'Continue',
      },
      (v) => fn(single ? [v] : v),
    );
  askChoice = (j?: any) => this.pickOptions(j.n, j.options, j.single, (c) => this.quiet('choose', j.id, c));
  askFile = (j?: any) =>
    this.ask(
      {
        t: 'Is this ' + j.n + '?',
        x: 'Your browser saved ' + j.file + '. Its name doesn’t say which mod it is.',
        yes: 'Yes, install it',
        no: 'No',
        noFn: () => this.quiet('accept_file', j.id, false),
      },
      () => this.quiet('accept_file', j.id, true),
    );
  review = (q?: any) => {
    clearTimeout(this.tm.insx);
    this.prevI = document.activeElement;
    this.setK({
      ins: {
        act: {},
        o: {},
        pick: 0,
        done: false,
        ...q,
      },
      insOut: false,
      menu: '',
    });
  };
  reviewEntry = (key?: any) => {
    if (!this.state.s.game.mods && !this.state.s.game.ready)
      return this.ask(
        {
          t: 'Where is your launcher?',
          x: 'Nyxara puts mods into the folders of VODKA, larp or the launcher you use. Choose its folder once, then every install is one click.',
          yes: 'Choose folders',
          no: 'Not now',
        },
        () => this.go('folders'),
      );
    const j = [...this.jobs.values()].find((x) => x.key === key);
    this.review({
      key,
      job: j ? j.id : 0,
      look: null,
      auto: !j && !this.state.s.game.running,
    });
    if (!j) this.lookUp(key, '');
  };
  lookUp = (key?: any, repo?: any) => {
    this.setIns(key, {
      look: null,
      bad: '',
      repo,
    });
    api('look_up', key, repo)
      .then((look) => {
        const q = this.state.k.ins,
          sure = q && q.key === key && q.auto && !look.why && !look.projects.length;
        this.setIns(key, {
          look,
          auto: !!sure,
        });
        if (sure) this.begin(key, 0);
      })
      .catch((why) =>
        this.setIns(key, {
          bad: String(why),
          auto: false,
        }),
      );
  };
  begin = (key?: any, pick?: any) => {
    this.setIns(key, {
      job: -1,
    });
    return this.do('get', key, pick)
      .then((id) =>
        this.setIns(key, {
          job: id,
        }),
      )
      .catch(() => this.hideIns());
  };
  setIns = (key?: any, o?: any) =>
    this.setK((k) =>
      k.ins && k.ins.key === key
        ? {
            ins: {
              ...k.ins,
              ...o,
            },
          }
        : {},
    );
  hideIns = () => {
    if (!this.state.k.ins || this.state.k.insOut) return;
    this.setK({
      insOut: true,
    });
    this.later(
      'insx',
      () => {
        this.setK((k) =>
          k.insOut
            ? {
                ins: null,
                insOut: false,
              }
            : {},
        );
        if (this.prevI && this.prevI.isConnected)
          this.prevI.focus({
            preventScroll: true,
          });
      },
      340,
    );
  };
  halt = (id?: any) => {
    const j = this.jobs.get(id);
    if (!j) return;
    this.ask(
      {
        t: 'Stop installing ' + j.n + '?',
        x: 'Anything downloaded so far is deleted. Your game files haven’t been changed.',
        yes: 'Stop installing',
        no: 'Keep going',
        danger: true,
      },
      () =>
        this.quiet('stop_job', id).then((ok) => {
          this.hideIns();
          this.toast(ok ? 'Install stopped' : j.n + ' had already finished installing', ok ? j.n : 'You can uninstall it from Mods.');
        }),
    );
  };
  insRef = (el?: any) => {
    if (el && el !== this.insEl) {
      this.insEl = el;
      setTimeout(() => {
        const f = el.querySelector('[data-f]:not(:disabled)');
        if (f)
          f.focus({
            preventScroll: true,
          });
      }, 30);
    }
    if (!el) this.insEl = null;
  };
  insV = () => {
    const k = this.state.k,
      s = this.state.s,
      q = k.ins;
    if (!q)
      return {
        on: false,
      };
    const web = !!q.key,
      e = web
        ? this.entry(q.key) || {
            n: '',
            by: '',
            v: '',
            cats: {},
          }
        : null,
      r = q.file,
      look = q.look,
      job = q.job && this.jobs.get(q.job),
      g = s.game,
      upd = (o?: any) =>
        this.setK((x) => ({
          ins: {
            ...x.ins,
            ...o,
          },
        }));
    const ph = q.done ? 'done' : job || q.job || q.auto ? 'work' : 'ready',
      pkg = r && r.package,
      files = (r && r.files) || [],
      act = (f?: any) => q.act[f.n] || 'Replace',
      old = files.filter((f) => f.own),
      go = files.filter((f) => !(f.own && act(f) === 'Keep')),
      total = go.reduce((a, f) => a + f.z, 0);
    const n = web ? e.n : r.n,
      v = web ? (look && look.v) || e.v : r.v || '',
      by = web ? e.by : r.by,
      notes = [],
      many = web && look && look.files.length > 1,
      projects = web && look && look.projects.length > 0;
    if (web) {
      if (q.bad)
        notes.push({
          w: 1,
          t: q.bad,
        });
      else if (!look)
        notes.push({
          w: 0,
          t: 'Looking for the files of this mod.',
        });
      else if (projects)
        notes.push({
          w: 0,
          t: 'Its page doesn’t say which GitHub project this is. Choose the right one below.',
        });
      else if (look.why)
        notes.push({
          w: 1,
          t: look.why,
        });
      else if (look.browser)
        notes.push({
          w: 0,
          t: 'Nyxara gets the file from the site and puts it in the right folder.',
        });
      else
        notes.push({
          w: 0,
          t: look.checked
            ? 'The download is compared with the fingerprint on GitHub.'
            : 'GitHub lists no fingerprint for this file, so only its size can be checked.',
        });
      if (look && !look.why)
        notes.push({
          w: 0,
          t: 'Nyxara checks every file before it goes into your game. That’s a help, not a guarantee.',
        });
    } else {
      if (r.old)
        notes.push({
          w: 0,
          t: 'You have version ' + r.old + '. This replaces it, and you can go back.',
        });
      const cl = go.filter((f) => f.own);
      if (cl.length)
        notes.push({
          w: 1,
          t: cl[0].own + ' also brings ' + cl[0].n + '. Whichever mod loads later wins.',
        });
      if (r.need && r.need.length)
        notes.push({
          w: 1,
          t: 'It needs ' + r.need.join(', ') + ', which isn’t on.',
        });
      if (pkg)
        notes.push({
          w: 0,
          t: 'This mod changes files inside the game’s archives. The RPF Manager installs it, and your archives stay as they are.',
        });
      notes.push({
        w: 1,
        t: 'This file came from your PC. Only install it if you trust where you got it.',
      });
    }
    const o: any = {
        a: q.o.a === undefined ? go.some((f) => f.own) : q.o.a,
        b: !!q.o.b,
        c: !!q.o.c,
      },
      f: any = {},
      t: any = {};
    ['a', 'b', 'c'].forEach((x) => {
      f[x] = o[x] ? 'fold on' : 'fold';
      t[x] = () =>
        upd({
          o: {
            ...q.o,
            [x]: !o[x],
          },
        });
    });
    const S =
        job && !job.web
          ? [
              ['Read the archive', 0, 74],
              ['Check the files', 74, 80],
              ['Prepare the files', 80, 94],
              ['Add to your load order', 94, 101],
            ]
          : [
              ['Download', 0, 70],
              ['Check the files', 70, 80],
              ['Prepare the files', 80, 94],
              ['Add to your load order', 94, 101],
            ],
      p = job ? job.p : q.job > 0 ? 99 : 0,
      at = S.findIndex((x) => p < x[2]),
      mid = q.mid,
      m = mid && this.mod(mid),
      put = q.put,
      res = q.res || {};
    const facts = web
      ? [
          ['Version', v || 'Not listed'],
          ['Size', (look && look.files.length && look.files[q.pick].z) || (look && look.z) || e.z || 'Not listed'],
          ['From', look ? look.from || 'Its page' : 'Looking'],
          ['Goes into', g.mods ? (g.name ? g.name + ' mods folder' : 'Your mods folder') : 'Your game folder'],
        ]
      : [
          ['Size', pkg ? bytes(r.z) : bytes(total)],
          ['Free space', bytes(g.free)],
          ['Goes into', pkg ? 'The game’s archives' : s.profile + ' profile'],
          ['Files', pkg ? 'Checked while installing' : String(go.length)],
        ];
    const list = projects
      ? look.projects.map((x) => ({
          n: x.n,
          x: [x.s ? plural(x.s, 'star') : '', x.x].filter(Boolean).join(', '),
          go: () => this.lookUp(q.key, x.n),
          on: false,
          c: 'op',
        }))
      : many
        ? look.files.map((x, i) => ({
            n: x.n,
            x: x.z,
            on: i === q.pick,
            c: i === q.pick ? 'op on' : 'op',
            go: () =>
              upd({
                pick: i,
              }),
          }))
        : [];
    return {
      on: true,
      ref: this.insRef,
      mk: 'mk iv' + (k.insOut ? ' bye' : ''),
      out: (ev) => {
        if (ev.target === ev.currentTarget) this.hideIns();
      },
      aria: 'Install ' + n,
      art: web
        ? artOf({
            ...e,
            key: q.key,
          })
        : m && m.art
          ? m.art
          : '=' + r.n,
      n,
      v,
      hv: !!v,
      by: [by && 'by ' + by, web ? Object.keys(e.cats)[0] : 'from your PC'].filter(Boolean).join(', '),
      hide: this.hideIns,
      ph,
      ready: ph === 'ready',
      work: ph === 'work',
      done: ph === 'done',
      web,
      run: ph === 'ready' && g.running,
      stopGame: () => this.launch(true),
      facts: facts.map(([a, b]) => ({
        n: a,
        w: b,
      })),
      notes: notes.map((x) => ({
        t: x.t,
        warn: !!x.w,
        ok: !x.w,
        c: x.w ? 'iw warn' : 'iw',
      })),
      list,
      pick: list.length > 0,
      lt: projects ? 'Which project is it?' : 'Which file fits?',
      any: old.length > 0,
      there: old.map((x) => {
        const a = act(x),
          set = (w?: any) => () =>
            upd({
              act: {
                ...q.act,
                [x.n]: w,
              },
            });
        return {
          n: x.n,
          x: 'From ' + x.own,
          lab: 'What to do with ' + x.n,
          keep: a === 'Keep',
          rep: a === 'Replace',
          kc: a === 'Keep' ? 'on' : '',
          rc: a === 'Replace' ? 'on' : '',
          k: set('Keep'),
          r: set('Replace'),
        };
      }),
      hf: files.length > 0,
      hd: !!(r && r.docs && r.docs.length),
      count: plural(go.length, 'file') + ' will be installed',
      files: go.slice(0, 300).map((x) => ({
        n: x.n,
        x:
          {
            plugin: 'Plugin',
            script: 'Script',
            config: 'Settings',
            archive: 'Archive',
          }[x.k] || 'File',
        z: bytes(x.z),
      })),
      docs: ((r && r.docs) || []).slice(0, 60).map((d) => ({
        n: d,
        x: /licen[cs]e|notice/i.test(d)
          ? 'Licence'
          : /change/i.test(d)
            ? 'What changed in each version'
            : /\.(png|jpe?g|webp)$/i.test(d)
              ? 'Picture'
              : 'Guide',
      })),
      o,
      f,
      t,
      s: {
        a: String(old.length),
        b: bytes(total),
        c: String(((r && r.docs) || []).length),
      },
      no: g.running || (web && !q.bad ? !look || !!look.why || projects : !web && !go.length && !pkg),
      go: () => {
        if (q.bad) return this.lookUp(q.key, q.repo);
        if (web) return this.begin(q.key, q.pick);
        const start = this.do(
          'install_file',
          q.path,
          files.filter((x) => x.own && act(x) === 'Keep').map((x) => x.n),
          q.choice,
        );
        upd({
          job: -1,
        });
        start
          .then((id) =>
            upd({
              job: id,
            }),
          )
          .catch(() => this.hideIns());
      },
      gl: q.bad ? 'Try again' : 'Install',
      page: () => this.quiet('open_site', q.key),
      p: Math.floor(p),
      ps: p / 100,
      wt:
        job && job.state === 'browser'
          ? 'Waiting for your browser'
          : job && job.state === 'queued'
            ? 'Next in line'
            : q.auto && !q.job
              ? 'Looking for the file'
              : 'Installing',
      wx: job ? (job.state === 'browser' ? 'Save the file, and Nyxara takes it from there.' : job.x || (at > 0 ? 'Almost there' : '')) : '',
      steps: S.map(([a], i) => ({
        t: a,
        ok: i < at,
        on: i === at,
        c: i < at ? 'iq ok' : i === at ? 'iq on' : 'iq',
        x: i < at ? 'Done' : i === at ? 'Now' : '',
      })),
      stop: () => (q.job > 0 ? this.halt(q.job) : this.hideIns()),
      dx: res.package
        ? 'It changes files inside the game’s archives. You find it in the RPF Manager, under Your mod.'
        : put
          ? put.ok
            ? 'It’s on in your ' +
              s.profile +
              ' profile, and every file is in the game.' +
              (put.at || []).map((x) => '\nPut into ' + x).join('')
            : put.waits
              ? 'It’s in place. Nyxara is getting ' + put.waits + ', which it needs, and installs it by itself.'
              : put.x
          : res.place
            ? 'It’s on in your ' + s.profile + ' profile. Nyxara is putting it into the game.'
            : res.on === false
              ? 'It’s switched off, as it was before.'
              : 'It’s on in your ' + s.profile + ' profile. Deploy your changes, then start the game as usual.',
      folder: () => this.quiet(res.package ? 'open_folder' : 'open_mod', res.package ? 'mods' : mid),
    };
  };

  /* ---- profiles ---- */
  swap = (n?: any) => {
    this.setK({
      menu: '',
    });
    const was = this.state.s.profile;
    if (n === was) return;
    this.do('use_profile', n)
      .then(() =>
        this.toast('Switched to ' + n, 'Deploy to load its mods in the game.', {
          undo: () => this.do('use_profile', was).then(() => this.toast('Back to ' + was)),
        }),
      )
      .catch(() => {});
  };
  make = (n?: any, from?: any, t?: any) => {
    this.setK({
      menu: '',
    });
    return this.do('new_profile', n, from || '')
      .then((name) => {
        this.toast(name + t, from ? 'With the same mods on' : 'All mods are off in it');
        return name;
      })
      .catch(() => {});
  };
  share = (n?: any) => {
    this.setK({
      menu: '',
    });
    this.do('share_profile', n)
      .then((r) => {
        if (!r.n)
          return this.ask(
            {
              t: n + ' has no mods on',
              x: 'Turn on at least one mod, then you can share it.',
              info: true,
            },
            null,
          );
        this.ask(
          {
            t: 'Share ' + n,
            x:
              'Send this code to another player. It holds the list of ' +
              plural(r.n, 'mod') +
              ' and their order, not the mods themselves. Nyxara gets those from their own pages.' +
              (r.own.length
                ? '\n\nOnly you have ' +
                  r.own.slice(0, 4).join(', ') +
                  (r.own.length > 4 ? ' and ' + (r.own.length - 4) + ' more' : '') +
                  ', so send ' +
                  (r.own.length === 1 ? 'it' : 'them') +
                  ' yourself.'
                : ''),
            code: r.code.length > 60 ? r.code.slice(0, 44) + '…' : r.code,
            yes: 'Copy code',
            no: 'Done',
          },
          () => this.copy(r.code, 'Code copied'),
        );
      })
      .catch(() => {});
  };
  photo = (n?: any) => {
    this.setK({
      menu: '',
    });
    this.quiet('profile_picture', n).then((ok) => ok && this.toast('Picture changed', n));
  };
  noPic = (n?: any) => {
    this.setK({
      menu: '',
    });
    this.quiet('profile_picture', n, true).then(() => this.toast('Picture removed', n));
  };
  pren = (n?: any) =>
    this.ask(
      {
        t: 'Rename ' + n,
        x: 'Its mods and settings stay the same.',
        input: n,
        lab: 'Profile name',
        yes: 'Rename',
      },
      (v) => v.trim() !== n && this.quiet('rename_profile', n, v).then((x) => x && this.toast('Renamed to ' + x)),
    );
  pdel = (n?: any) => {
    if (n === this.state.s.profile)
      return this.ask(
        {
          t: n + ' is in use',
          x: 'Switch to another profile first, then you can delete this one.',
          info: true,
        },
        null,
      );
    this.ask(
      {
        t: 'Delete ' + n + '?',
        x: 'Its mod list and load order are deleted. Your mods stay.',
        yes: 'Delete profile',
        danger: true,
      },
      () =>
        this.quiet('delete_profile', n).then(() =>
          this.toast(n + ' deleted', '', {
            undo: () => this.quiet('undelete_profile').then(() => this.toast(n + ' is back')),
          }),
        ),
    );
  };
  face = (p?: any) => ({
    c: 'pfa ' + (p.img ? '' : p.a),
    i: '',
    g: p.img,
  });
  quit = () => {
    const n = this.state.s.pending.length,
      busy = this.state.k.dep;
    if (this.o.tray && !busy) return api('window', 'close');
    this.ask(
      {
        t: 'Close Nyxara?',
        x: busy
          ? 'It’s still deploying. Closing now could leave the game half changed.'
          : n
            ? 'You have ' + plural(n, 'change') + ' that aren’t deployed. They’ll still be here next time.'
            : 'Your mods stay as they are.',
        yes: 'Close',
        danger: busy,
      },
      () => api('window', 'quit'),
    );
  };
  upd = () => {
    if (this.state.k.uc) return;
    this.setK({
      uc: true,
    });
    this.toast('Checking for updates', '', {
      id: 'up',
      load: true,
    });
    api('check_release')
      .then((r) => {
        this.setK({
          uc: false,
          checked: true,
        });
        if (!r.newer)
          return this.toast(
            'You have the latest version',
            r.newest ? 'Newest release on GitHub: ' + r.newest : 'No versions are published yet',
            {
              id: 'up',
            },
          );
        this.drop('up');
        this.offer(r);
      })
      .catch((why) => {
        this.setK({
          uc: false,
        });
        this.toast('Couldn’t check', String(why), {
          id: 'up',
          kind: 'warn',
        });
      });
  };
  offer = (r?: any, version?: any) =>
    this.ask(
      {
        t: 'Nyxara ' + (version || r.newer) + ' is ready',
        x:
          (r.notes ? readable(r.notes) + '\n\n' : '') +
          (r.can ? 'Nyxara downloads it, checks it and opens again by itself.' : 'Get it from the GitHub page.'),
        yes: r.can ? 'Update' : 'Open GitHub',
        no: 'Not now',
      },
      () => {
        if (r.can)
          this.toast('Getting Nyxara ' + (version || r.newer), '', {
            id: 'up',
            load: true,
          });
        this.do('install_release', version || '')
          .then(() => this.drop('up'))
          .catch(() => this.drop('up'));
      },
    );
  opt = (key?: any, v?: any, t?: any, x?: any) => {
    const old = this.o[key];
    this.do('set_options', {
      [key]: v,
    })
      .then(
        () =>
          t &&
          this.toast(t, x, {
            undo: () =>
              this.do('set_options', {
                [key]: old,
              }).then(() => this.toast('Change undone', t)),
          }),
      )
      .catch(() => {});
  };

  /* ---- what the shared parts of the pages show ---- */
  kv() {
    const k = this.state.k,
      s = this.state.s,
      a = k.ask,
      g = s.game,
      n = s.pending.length,
      o = s.options,
      tg: any = {},
      m: any = {},
      mc: any = {},
      me = s.profiles.find((p) => p.n === s.profile) || s.profiles[0],
      on = s.mods.filter((x) => x.on).length,
      no = () => this.shut(),
      open = s.conflicts.filter((c) => c.state === 'open').length;
    ['launch', 'prof', 'pact', 'more', 'cat', 'mod'].forEach((q) => {
      m[q] = k.menu === q;
      mc[q] = 'mu' + (m[q] ? ' on' : '');
      tg[q] = () =>
        this.setK((x) => ({
          menu: x.menu === q ? '' : q,
        }));
    });
    const many = a && a.many,
      yes = () => {
        if (k.out) return;
        if (a.input != null && !k.v.trim()) return;
        const v = many ? k.many : k.v;
        this.shut(true);
        if (a.fn) a.fn(v);
      },
      f = this.face(me),
      P = this.state.page;
    const nav: any = {};
    ['library', 'profiles', 'conflicts', 'browse', 'game', 'rpf', 'logs', 'settings'].forEach((q) => {
      nav[q] = {
        a: P === q || (q === 'settings' && P === 'folders') ? 'page' : undefined,
        c: P === q || (q === 'settings' && P === 'folders') ? 'hn on' : 'hn',
        r: P === q || (q === 'settings' && P === 'folders') ? 'rl hn on' : 'rl hn',
      };
    });
    return {
      slim: P === 'rpf' ? '' : 'slim',
      uc: k.uc,
      uw: k.uc ? 'ks rv' : '',
      ux: k.uc
        ? 'Checking for updates'
        : s.newer
          ? 'Version ' + s.newer + ' is ready'
          : k.checked
            ? 'You have the latest version'
            : 'Made by Aciseus',
      ul: s.newer ? 'Get the new version' : 'Check for updates',
      ver: s.ver,
      build: 'Nyxara ' + s.ver,
      nav,
      hot: k.hot,
      ins: this.insV(),
      m,
      mc,
      tg,
      n,
      tpos:
        'ts' +
        ({
          'Top right': ' tr',
          'Bottom left': ' bl',
        }[o.tpos] || ''),
      nm: s.mods.length || '',
      nc: open || '',
      nu: Object.keys(s.updates).length || '',
      p: s.profile,
      min: () => api('window', 'min'),
      max: () => api('window', 'max'),
      quit: this.quit,
      run: g.running,
      idle: !g.running,
      play: () => this.launch(true),
      plain: () => this.launch(false),
      playText: g.starting ? 'Starting' : g.running ? 'Stop game' : 'Launch with mods',
      gdir: () => {
        this.setK({
          menu: '',
        });
        this.quiet('open_folder', 'game');
      },
      upd: () => this.upd(),
      deploy: () => this.deploy(),
      depText: k.dep ? 'Deploying' : n ? 'Deploy ' + plural(n, 'change') : 'Deployed',
      pfa: f.c,
      pfg: f.g,
      pfi: f.i,
      pfx: on ? plural(on, 'mod') + ' on' : 'No mods on',
      profs: s.profiles.map((p) => ({
        key: p.n,
        t: p.n,
        on: p.n === s.profile,
        c: p.n === s.profile ? 'pfr on' : 'pfr',
        a: this.face(p).c,
        g: p.img,
        i: '',
        x: p.on ? plural(p.on, 'mod') + ' on' : 'No mods on',
        go: () => this.swap(p.n),
      })),
      pmg: P !== 'profiles',
      pnew: () =>
        this.ask(
          {
            t: 'New profile',
            x: 'All mods are off in it at first.',
            input: '',
            lab: 'Profile name',
            yes: 'Create profile',
          },
          (v) => this.make(v, '', ' created'),
        ),
      pren: () => this.pren(me.n),
      ppic: () => this.photo(me.n),
      phas: !!me.img,
      pnop: () => this.noPic(me.n),
      pdup: () => this.make(me.n + ' copy', me.n, ' created'),
      pshare: () => this.share(me.n),
      toasts: k.t.map((t) => ({
        key: t.slot,
        t: t.t,
        x: t.x,
        has: !!t.x,
        ok: t.kind === 'ok',
        warn: t.kind === 'warn',
        load: t.kind === 'load',
        c: t.on ? 'tw on' : 'tw',
        ord: t.ord,
        un: !!t.undo,
        undo: () => {
          this.drop(t.id);
          Promise.resolve(t.undo()).catch(() => {});
        },
        bye: () => this.drop(t.id),
        hold: () => clearTimeout(this.tm['t' + t.id]),
        let: () => t.kind !== 'load' && this.arm(t.id, 2500),
      })),
      ask: a
        ? {
            on: true,
            mk: k.out ? 'mk bye' : 'mk',
            two: !!a.alt,
            one: !a.alt,
            code: a.code || false,
            has: !!(a.rows && a.rows.length),
            rows: a.rows || [],
            sp: !!a.specs,
            specs: a.specs || [],
            ref: this.askRef,
            t: a.t,
            x: a.x,
            inp: a.input != null,
            lab: a.lab || 'Name',
            v: k.v,
            onV: (e) =>
              this.setK({
                v: e.target.value,
              }),
            key: (e) => {
              if (e.key === 'Enter') {
                e.preventDefault();
                yes();
              }
            },
            list: !!a.opts,
            opts: (a.opts || []).map((t) => {
              const is = many ? (k.many || []).includes(t) : k.v === t;
              return {
                key: t,
                t,
                on: is,
                c: is ? 'op on' : 'op',
                go: () =>
                  many
                    ? this.setK((q) => ({
                        many: is ? q.many.filter((x) => x !== t) : q.many.concat(t),
                      }))
                    : this.setK({
                        v: t,
                      }),
              };
            }),
            can: !a.info,
            nol: a.no || 'Cancel',
            no,
            out: (e) => {
              if (e.target === e.currentTarget) no();
            },
            alt: a.alt || false,
            goAlt: () => {
              this.shut(true);
              a.altFn();
            },
            yes,
            yl: a.yes || 'OK',
            yc: a.danger ? 'mb r' : 'mb w',
            dis: (a.input != null && !k.v.trim()) || (many && !(k.many || []).length),
          }
        : {
            on: false,
          },
    };
  }
  rootRef = (el?: any) => {
    this.rootEl = el;
  };
  askRef = (el?: any) => {
    this.askEl = el;
  };

  /* Every page has its own style sheet, which counts while <html> carries the page's name. */
  dress = (name?: any) => {
    if (this.dressed === name) return;
    this.dressed = name;
    document.documentElement.dataset.page = name;
  };
  render() {
    const o = this.o,
      s = this.state.s,
      name = this.state.page,
      me = this.page(name),
      k = this.kv(),
      v = {
        ...me.vals(),
        k,
      },
      show = me.view ? me.view() : name;
    this.dress(name);
    const first = name === 'folders' && !me.back;
    this.zoom =
      {
        Small: 0.92,
        Large: 1.1,
      }[o.text] || 1;
    const frame = {
      minHeight: 0,
      display: 'flex',
      background: 'var(--amb)',
      color: 'var(--tx)',
      fontFamily: "'Geist', sans-serif",
      fontSize: 14,
    };
    const View = VIEWS[show];
    const inside =
      name === 'welcome' ? (
        <div
          key="w"
          className="app"
          style={{
            ...frame,
            fontSize: 15,
          }}
        >
          <Welcome v={v} />
        </div>
      ) : (
        <div key="a" className={first ? 'app first' : 'app'} style={frame}>
          <Fragment key="side">
            {name === 'rpf' || first ? null : <Side v={v} />}
            {first ? null : <Rail v={v} />}
          </Fragment>
          <Fragment key={show}>
            <View v={v} />
          </Fragment>
        </div>
      );
    return (
      <div
        className={'shell th th-' + o.theme + (o.glow ? '' : ' flat') + ' bg-bg'}
        style={{
          ['--cu' as any]: o.accent,
        }}
      >
        <div
          className={
            'wn' +
            (this.still() ? ' still' : '') +
            ({
              Small: ' z1',
              Large: ' z3',
            }[o.text] || '')
          }
          ref={this.rootRef}
        >
          {inside}
        </div>
        <Symbols v={v} />
        <Over v={v} />
        <Install v={v} />
      </div>
    );
  }
}
