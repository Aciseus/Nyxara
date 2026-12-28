import { SECTION_WORDS } from '../lib/sections';
import { api } from '../lib/api';
import { Page, plural } from '../lib/page';
import { LANGS } from '../lib/words';

/* ---------------------------------------------------------------- Settings */
export const THEMES = [
  ['bw', 'Black and white'],
  ['day', 'Daylight'],
  ['black', 'True black'],
  ['vice', 'Vice'],
  ['sunset', 'Sunset'],
  ['ocean', 'Ocean'],
  ['lagoon', 'Lagoon'],
  ['forest', 'Forest'],
  ['crimson', 'Crimson'],
  ['lavender', 'Lavender'],
  ['gold', 'Gold'],
  ['slate', 'Slate'],
  ['custom', 'Your colour'],
];
export const OPT = {
  size: ['Comfortable', 'Compact'],
  text: ['Small', 'Normal', 'Large'],
  upd: ['Automatic', 'Ask me', 'Never'],
  keep: ['5', '10', '20'],
  dls: ['1', '3', '5'],
  cap: ['No limit', '10 MB/s', '50 MB/s'],
  tpos: ['Bottom right', 'Bottom left', 'Top right'],
  tlen: ['Short', 'Normal', 'Long'],
  chan: ['Stable', 'Preview'],
  thr: ['2', '4', '8', '16'],
  mem: ['1 GB', '2 GB', '4 GB', '8 GB'],
  tex: ['Low', 'Medium', 'High'],
  console: ['Automatic', 'Series S', 'Series X'],
};
export const NAMES: any = {
  boot: 'Open Nyxara when Windows starts',
  tray: 'Keep running in the tray',
  disc: 'Show the disclaimer every time',
  glow: 'Soft gradients',
  art: 'Show cover art',
  smooth: 'Smooth scrolling',
  mot: 'Reduce motion',
  hw: 'Hardware acceleration',
  auto: 'Put new mods into the game straight away',
  chk: 'Check new mods for conflicts',
  sort: 'Sort new mods automatically',
  saves: 'Save games for each profile',
  border: 'Borderless window',
  windowed: 'Run in a window',
  eye: 'Start without BattlEye',
  close: 'Close Nyxara after launch',
  away: 'Put mods away after playing',
  hold: 'Hold scripts back after a game update',
  arch: 'Keep downloaded files',
  pop: 'Show notifications',
  snd: 'Play a sound',
  name: 'Show my name on shared profiles',
};
export const LAB: any = {
  theme: 'Theme',
  accent: 'Your colour',
  lang: 'Language',
  size: 'List size',
  text: 'Text size',
  thr: 'Processor threads',
  mem: 'Memory for indexing',
  tex: 'Preview quality',
  keep: 'Game versions to keep',
  console: 'Console type',
  upd: 'Update mods',
  dls: 'Downloads at once',
  cap: 'Speed limit',
  tpos: 'Position',
  tlen: 'How long they stay',
  chan: 'Version type',
  ...NAMES,
};
export const SECS = [
  'General',
  'Appearance',
  'Language',
  'Game folders',
  'Performance',
  'Mods',
  'Game',
  'Downloads',
  'Notifications',
  'Privacy',
  'Shortcuts',
  'Updates',
  'About',
];
export class SettingsPage extends Page {
  [key: string]: any;
  constructor(app?: any) {
    super(app, {
      sec: 'General',
      q: '',
      pc: null,
      rb: false,
      fo: null,
    });
  }
  mount() {
    if (!this.state.pc)
      this.look().then((pc) =>
        this.setState({
          pc,
        }),
      );
    api('folders')
      .then((fo) =>
        this.setState({
          fo,
        }),
      )
      .catch(() => {});
  }
  /* What the search box looks through: the words that each section really shows. */
  words(sec?: any) {
    const t = SECTION_WORDS[sec],
      sp = this.A.sp;
    return t
      .concat(sp ? t.map((x) => sp.say(x)) : [])
      .join(' ')
      .toLowerCase();
  }
  look = async () => {
    let gpu = '';
    try {
      const c = document.createElement('canvas'),
        gl = c.getContext('webgl'),
        x = gl && gl.getExtension('WEBGL_debug_renderer_info');
      gpu = gl ? String(gl.getParameter(x ? x.UNMASKED_RENDERER_WEBGL : gl.RENDERER) || '') : '';
      const l = gl && gl.getExtension('WEBGL_lose_context');
      if (l) l.loseContext();
    } catch (e) {
      /* none */
    }
    const a = gpu.match(/^ANGLE \((.*)\)$/);
    if (a) {
      const q = a[1].split(', ');
      gpu = q[1] || q[0];
    }
    gpu = gpu
      .replace(/ ?\(0x[0-9a-f]+\)/gi, '')
      .replace(/ (Direct3D|OpenGL|vs_).*$/, '')
      .replace(/\/PCIe.*$/, '')
      .replace(/\((R|TM)\)/g, '')
      .trim();
    const soft = /SwiftShader|llvmpipe|Basic Render/i.test(gpu),
      tier = !gpu
        ? 0
        : soft || /HD Graphics|UHD|GT \d{3}\b|MX\d{3}/i.test(gpu)
          ? 1
          : /RTX|RX [679]\d{3}|Arc [AB][57]\d\d/i.test(gpu)
            ? 3
            : 2;
    const hz = await new Promise((done) => {
      const t = [],
        end = () => {
          const d = t
              .slice(1)
              .map((x, i) => x - t[i])
              .sort((x, y) => x - y),
            m = d[Math.floor(d.length / 2)],
            r = m ? 1000 / m : 0;
          done(d.length < 10 ? 0 : [60, 75, 90, 120, 144, 165, 180, 240, 360].find((v) => Math.abs(v - r) < v * 0.05) || 0);
        },
        f = (x?: any) => {
          t.push(x);
          if (t.length > 40) end();
          else requestAnimationFrame(f);
        };
      requestAnimationFrame(f);
      setTimeout(end, 1200);
    });
    const real = await api('computer').catch(() => ({}));
    return {
      gpu: soft ? 'No graphics card in use' : gpu,
      soft,
      tier,
      cpu: real.threads || navigator.hardwareConcurrency || 0,
      ram: real.memory || 0,
      vram: real.video || 0,
      w: screen.width,
      h: screen.height,
      px: Math.round(screen.width * devicePixelRatio) + ' x ' + Math.round(screen.height * devicePixelRatio),
      hz,
    };
  };
  specs = (p?: any) => {
    const no = 'Couldn’t be read';
    return [
      {
        n: 'Graphics card',
        w: p ? (p.gpu || no) + (p.vram ? ', ' + p.vram + ' GB' : '') : 'Checking',
      },
      {
        n: 'Processor',
        w: p ? (p.cpu ? plural(p.cpu, 'thread') : no) : 'Checking',
      },
      {
        n: 'Memory',
        w: p ? (p.ram ? p.ram + ' GB' : no) : 'Checking',
      },
      {
        n: 'Display',
        w: p ? p.px + (p.hz ? ', ' + p.hz + ' Hz' : '') : 'Checking',
      },
    ];
  };
  best = (p?: any) => {
    const o: any = {};
    if (p.cpu) {
      o.thr = p.cpu >= 24 ? '16' : p.cpu >= 12 ? '8' : p.cpu >= 6 ? '4' : '2';
      o.dls = p.cpu >= 12 ? '5' : p.cpu >= 4 ? '3' : '1';
    }
    if (p.ram) {
      o.mem = p.ram >= 31 ? '8 GB' : p.ram >= 15 ? '4 GB' : p.ram >= 7 ? '2 GB' : '1 GB';
      o.art = p.ram >= 4;
    }
    if (p.tier) {
      o.hw = !p.soft;
      o.tex = ['', 'Low', 'Medium', 'High'][p.tier];
      o.glow = p.tier > 1;
      o.smooth = !p.soft;
      o.mot = p.soft;
    }
    o.text = p.w >= 2300 ? 'Large' : p.w < 1200 ? 'Small' : 'Normal';
    o.size = p.h < 900 ? 'Compact' : 'Comfortable';
    return o;
  };
  say1 = (k?: any, v?: any) =>
    v === true ? 'On' : v === false ? 'Off' : k === 'theme' ? (THEMES.find((t) => t[0] === v) || ['', v])[1] : String(v);
  moves = (to?: any) => {
    const S = this.o;
    return Object.keys(LAB)
      .filter((k) => k in to && to[k] !== S[k])
      .map((k) => ({
        k,
        n: LAB[k],
        w: this.say1(k, S[k]),
        w2: this.say1(k, to[k]),
      }))
      .map((r) => ({
        ...r,
        w: r.w + ' → ' + r.w2,
      }));
  };
  put = (to?: any, t?: any, x?: any) => {
    const old: any = {};
    Object.keys(to).forEach((k) => {
      old[k] = this.o[k];
    });
    this.app.quiet('set_options', to).then(() =>
      this.app.toast(t, x, {
        undo: () => this.app.quiet('set_options', old).then(() => this.app.toast('Change undone', t)),
      }),
    );
  };
  recommend = () => {
    const A = this.app;
    if (this.state.rb) return;
    this.setState({
      rb: true,
    });
    A.toast('Checking your PC', 'Graphics card, processor, memory and display', {
      id: 'pc',
      load: true,
    });
    this.look().then((pc) => {
      this.setState({
        pc,
        rb: false,
      });
      A.drop('pc');
      const to = this.best(pc),
        rows = this.moves(to),
        specs = this.specs(pc),
        use: any = {};
      rows.forEach((r) => {
        use[r.k] = to[r.k];
      });
      if (!rows.length)
        return A.ask(
          {
            t: 'Your settings already fit your PC',
            x: 'Nothing needs to change.',
            specs,
            info: true,
          },
          null,
        );
      A.ask(
        {
          t: 'Apply recommended settings?',
          x: 'Chosen for this PC. ' + plural(rows.length, 'setting') + ' will change.',
          specs,
          rows,
          yes: 'Apply Recommended Settings',
        },
        () => this.put(use, 'Recommended settings applied', plural(rows.length, 'setting') + ' changed'),
      );
    });
  };
  defaults = () => {
    const A = this.app;
    api('usual_options')
      .then((all) => {
        const rows = this.moves(all),
          to: any = {};
        rows.forEach((r) => {
          to[r.k] = all[r.k];
        });
        if (!rows.length)
          return A.ask(
            {
              t: 'Everything is already at its default',
              x: 'You haven’t changed any settings, so there’s nothing to reset.',
              info: true,
            },
            null,
          );
        A.ask(
          {
            t: 'Reset to default settings?',
            x:
              plural(rows.length, 'setting') +
              (rows.length === 1 ? ' goes' : ' go') +
              ' back to the original value. Your mods, profiles and folders stay as they are.',
            rows,
            yes: 'Apply Default Settings',
            danger: true,
          },
          () => this.put(to, 'Default settings applied', plural(rows.length, 'setting') + ' reset'),
        );
      })
      .catch(A.wrong);
  };
  versions = () => {
    const A = this.app;
    A.toast('Asking GitHub', '', {
      id: 'vs',
      load: true,
    });
    api('releases')
      .then((l) => {
        A.drop('vs');
        if (!l.length)
          return A.ask(
            {
              t: 'No versions are published yet',
              x: 'You find new ones on the GitHub page.',
              info: true,
            },
            null,
          );
        A.ask(
          {
            t: 'Which version?',
            x: 'Nyxara downloads it, checks it and opens again by itself. Your mods stay.',
            opts: l.map((r) => r.v),
            yes: 'Use this version',
          },
          (v) => {
            A.toast('Getting Nyxara ' + v, '', {
              id: 'vs',
              load: true,
            });
            A.quiet('install_release', v).then(() => A.drop('vs'));
          },
        );
      })
      .catch((why) => {
        A.drop('vs');
        A.wrong(why);
      });
  };
  vals() {
    const s = this.state,
      A = this.app,
      S = this.o,
      o: any = {},
      is: any = {},
      g: any = {},
      tc: any = {},
      ton: any = {},
      tgo: any = {},
      q = s.q.trim().toLowerCase();
    const T: any = {
      disc: ['The disclaimer shows every time', 'The disclaimer is hidden'],
      mot: ['Motion is reduced', 'Motion is back on'],
      pop: ['Notifications are on', 'Notifications are off'],
    };
    const name = () =>
      A.ask(
        {
          t: 'Your name',
          x: 'Friends see it when they open your code.',
          input: S.who || '',
          lab: 'Name',
          yes: 'Save',
        },
        (v) =>
          A.quiet('set_options', {
            name: true,
            who: v.trim().slice(0, 40),
          }),
      );
    const RISK: any = {
      chk: [
        true,
        {
          t: 'Stop checking new mods?',
          x: 'Two mods could change the same file without you knowing, and the game may crash.',
          yes: 'Stop checking',
          danger: true,
        },
      ],
      eye: [
        false,
        {
          t: 'Start without BattlEye?',
          x: 'Only for story mode. Never go online like this: Rockstar Games can ban accounts. A game version that doesn’t know this option ignores it.',
          yes: 'Turn on',
          danger: true,
        },
      ],
    };
    Object.keys(NAMES).forEach((k) => {
      const go = () => A.opt(k, !S[k], T[k] ? T[k][S[k] ? 1 : 0] : NAMES[k] + (S[k] ? ' is off' : ' is on'));
      o[k] = {
        on: S[k],
        c: S[k] ? 'sw on' : 'sw',
        go:
          k === 'saves' && !S[k]
            ? () => A.quiet('choose_saves')
            : k === 'name' && !S[k]
              ? name
              : RISK[k] && RISK[k][0] === S[k]
                ? () => A.ask(RISK[k][1], go)
                : go,
      };
    });
    Object.keys(OPT).forEach((k) => {
      g[k] = OPT[k].map((t) => ({
        key: t,
        t,
        on: S[k] === t,
        c: S[k] === t ? 'ch on' : 'ch',
        go: () => {
          if (S[k] === t) return;
          const go = () => A.opt(k, t, LAB[k], t);
          if (t === 'Preview')
            A.ask(
              {
                t: 'Switch to preview versions?',
                x: 'They get new features early but have more bugs.',
                yes: 'Switch',
              },
              go,
            );
          else go();
        },
      }));
    });
    THEMES.forEach(([id, n]) => {
      const on = S.theme === id;
      ton[id] = on;
      tc[id] = on ? 'tc on' : 'tc';
      tgo[id] = () => !on && A.opt('theme', id, 'Theme', n);
    });
    const found = SECS.filter((k) => !q || this.words(k).includes(q)),
      sec = found.includes(s.sec) ? s.sec : found[0];
    SECS.forEach((k) => {
      is[k.replace(' ', '_')] = k === sec;
    });
    const pick = (v?: any) => v !== S.lang && A.opt('lang', v, 'Language', LANGS.find((l) => l[0] === v)[1]),
      G = this.s.game,
      fold = (k?: any) => {
        const p = s.fo && s.fo.now[k],
          r = p && s.fo.found[k].find((x) => x[0] === p);
        return {
          p: p || 'Not set',
          t: r
            ? r[1].map((t) => ({
                t: t[0],
                c: 'tg ' + t[1],
              }))
            : [],
        };
      };
    return {
      langs: LANGS.map((l) => ({
        key: l[0],
        n: l[1],
        e: l[0],
        code: l[2],
        on: S.lang === l[0],
        c: S.lang === l[0] ? 'lg on' : 'lg',
        go: () => pick(l[0]),
      })),
      sysLang: () => {
        const c = (navigator.language || 'en').slice(0, 2).toLowerCase(),
          l = LANGS.find((x) => x[2] === c);
        if (!l)
          A.toast('Your system language isn’t available yet', '', {
            kind: 'warn',
          });
        else if (l[0] === S.lang) A.toast('It already matches your system', l[1]);
        else pick(l[0]);
      },
      fo: {
        m: fold('m'),
        g: fold('g'),
        l: fold('l'),
      },
      q: s.q,
      onQ: (e) =>
        this.setState({
          q: e.target.value,
        }),
      miss: !found.length,
      o,
      g,
      is,
      tc,
      ton,
      tgo,
      accent: S.accent,
      onAccent: (e) => {
        const v = e.target.value;
        A.setState((x) => ({
          s: {
            ...x.s,
            options: {
              ...x.s.options,
              accent: v,
              theme: 'custom',
            },
          },
        }));
        this.later(
          'ac',
          () =>
            A.quiet('set_options', {
              accent: v,
              theme: 'custom',
            }),
          250,
        );
      },
      secs: found.map((t) => ({
        key: t,
        t,
        ic: '#s-' + t.toLowerCase().replace(' ', '-'),
        c: sec === t ? 'li on' : 'li',
        go: () =>
          this.setState({
            sec: t,
          }),
      })),
      gdir: G.dir || 'Not set',
      test: () =>
        A.toast('This is a notification', 'It slides in, then leaves by itself.', {
          kind: 'warn',
        }),
      upx: A.kv().ux === 'Made by Aciseus' ? 'Nyxara asks GitHub when you open it' : A.kv().ux,
      chk: () => A.kv().upd(),
      lib: G.library,
      mvLib: () => A.quiet('move_library').then((ok) => ok && A.toast('Your mods were moved', this.s.game.library)),
      dldir: G.downloads,
      chDl: () => A.quiet('choose_downloads'),
      repDir: () => A.quiet('open_folder', 'reports'),
      dataDir: () => A.quiet('open_folder', 'data'),
      vers: this.versions,
      lic: () =>
        A.ask(
          {
            t: 'Licence',
            x: 'Nyxara is proprietary. You can contribute to the official repository, but not sell or redistribute the code. The parts other people made keep their own licences.',
            yes: 'Show their licences',
            no: 'Close',
          },
          () => A.quiet('open_notices'),
        ),
      wipe: this.defaults,
      recGo: this.recommend,
      recBusy: s.rb,
      pc: this.specs(s.pc),
    };
  }
}
