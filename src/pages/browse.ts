import { api } from '../lib/api';
import { Page, artOf, plural, when } from '../lib/page';

export const FICO: any = {
  Vehicles: 'car',
  Tools: 'wrench',
  Player: 'user-round',
  Scripts: 'code-xml',
  'Paint Jobs': 'paint-roller',
  Maps: 'map',
  Weapons: 'crosshair',
  Graphics: 'sun-medium',
  Miscellaneous: 'shapes',
};
export const SUBI: any = {
  Cars: 'car',
  Motorcycles: 'motorcycle',
  'Trucks and vans': 'truck-medical',
  Boats: 'sailboat',
  Aircraft: 'location-dot',
  Emergency: 'truck-medical',
  Handling: 'gauge-high',
  'Mod loaders': 'plug',
  'Mod managers': 'wrench',
  'Archive tools': 'box',
  Editors: 'hammer',
  'Maps and trackers': 'location-dot',
  Clothing: 'shirt',
  Characters: 'users',
  'Hair and tattoos': 'scissors',
  Animations: 'shoe-prints',
  Abilities: 'shield-halved',
  'Mod menus': 'terminal',
  'Script hooks': 'plug',
  'Missions and jobs': 'flag',
  Gameplay: 'gamepad',
  'Police and crime': 'shield-halved',
  'Vehicle scripts': 'car-side',
  Multiplayer: 'users',
  'Car liveries': 'car-side',
  'Police and emergency': 'truck-medical',
  Racing: 'flag',
  'Brands and companies': 'box',
  'Aircraft and boats': 'sailboat',
  Interiors: 'couch',
  Buildings: 'city',
  'Islands and areas': 'location-dot',
  'Roads and tracks': 'road',
  Nature: 'tree',
  Pistols: 'gun',
  'Rifles and SMGs': 'crosshairs',
  'Shotguns and heavy': 'gun',
  Melee: 'hammer',
  Attachments: 'crosshairs',
  'Damage and recoil': 'crosshairs',
  'Lighting and weather': 'cloud-showers-heavy',
  Textures: 'trowel-bricks',
  'Shaders and presets': 'wand-magic-sparkles',
  'HUD and interface': 'table-columns',
  Performance: 'gauge-high',
  'Audio and radio': 'radio',
  'Save games': 'floppy-disk',
  'Fixes and tweaks': 'wrench',
  'Intro and loading': 'image',
  Languages: 'table-columns',
};
export const howMany = (v?: any) => {
  const m = String(v || '')
    .replace(/[,\s\u00a0]/g, '')
    .match(/([\d.]+)([kKmM]?)/);
  return m
    ? parseFloat(m[1]) *
        ({
          k: 1e3,
          m: 1e6,
        }[m[2].toLowerCase()] || 1)
    : 0;
};
export class BrowsePage extends Page {
  [key: string]: any;
  constructor(app?: any) {
    super(app, {
      q: '',
      cat: '',
      sub: '',
      open: '',
      sel: '',
      sort: 0,
      pics: [],
    });
    this.map = new Map();
    this.away = [];
  }
  list = (d?: any) => {
    this.map = new Map(d.rows.map((r) => [r.key, r]));
    this.away = d.away;
    this.loaded = true;
    this.app.draw();
  };
  row = (r?: any) => {
    if (this.map.has(r.key)) {
      this.map.set(r.key, r);
      this.later('row', () => this.app.draw(), 120);
    }
  };
  barRef = (el?: any) => {
    this.bar = el;
  };
  mount() {
    this.pills();
    if (this.bar) {
      this.ro = new ResizeObserver(() => this.pills(true));
      this.ro.observe(this.bar);
    }
  }
  unmount() {
    if (this.ro) this.ro.disconnect();
  }
  updated() {
    this.pills();
    this.gallery();
  }
  /* Pictures of the mod on the right: fetched when it is chosen. */
  gallery = () => {
    const r = this.map.get(this.cur),
      n = r ? Math.min(6, r.pics.length) : 0,
      mark = this.cur + n;
    if (mark === this.gm || this.app.state.page !== 'browse') return;
    this.gm = mark;
    const pics = [];
    this.state.pics = [];
    for (let i = 0; i < n; i += 1)
      api('picture', r.key, i)
        .then((src) => {
          if (src && this.gm === mark && src !== r.art) {
            pics[i] = src;
            this.setState({
              pics: pics.filter(Boolean),
            });
          }
        })
        .catch(() => {});
  };
  pills = (snap?: any) => {
    const b = this.bar;
    if (!b || !b.isConnected) return;
    b.querySelectorAll('[data-pill]').forEach((p) => {
      const key = this.state[p.dataset.pill],
        el = key && b.querySelector('[data-c="' + key + '"]');
      if (!el) {
        p.style.opacity = 0;
        p.dataset.off = '1';
        return;
      }
      const l = el.offsetLeft,
        t = el.offsetTop,
        c =
          'inset(' + t + 'px ' + (b.clientWidth - l - el.offsetWidth) + 'px ' + (b.clientHeight - t - el.offsetHeight) + 'px ' + l + 'px)';
      if (p.style.opacity === '1' && p.style.clipPath === c) return;
      if (snap || p.dataset.off !== '0') {
        p.style.transition = 'opacity .3s ease';
        p.style.clipPath = c;
        void p.offsetWidth;
      } else p.style.transition = '';
      p.style.clipPath = c;
      p.style.opacity = 1;
      p.dataset.off = '0';
    });
  };
  hover = (t?: any) => {
    clearTimeout(this.tm.hov);
    if (this.state.open !== t)
      this.setState({
        open: t,
      });
  };
  vals() {
    const s = this.state,
      A = this.app,
      q = s.q.trim().toLowerCase(),
      all = [...this.map.values()],
      jobs = new Map([...A.jobs.values()].filter((j) => j.key).map((j) => [j.key, j])),
      have = this.s.have,
      F = A.first.filters;
    const st = (r?: any) => {
      const j = jobs.get(r.key),
        mid = have[r.key],
        up = mid && this.s.updates[mid];
      return {
        add: !j && !mid,
        busy: !!j,
        done: !!mid && !j,
        stop: () => A.reviewEntry(r.key),
        go: () => A.reviewEntry(r.key),
        w: j ? (j.state === 'browser' ? 'Browser' : j.state === 'queued' ? 'Waiting' : Math.floor(j.p) + '%') : '',
        pw: j ? Math.floor(j.p) + '%' : '0%',
        rm: () => A.gone([mid]),
        up: !!up && !j,
        upd: () => A.page('library').update(mid),
      };
    };
    const hit = (r?: any) =>
        (!s.cat || r.cats[s.cat]) &&
        (!s.sub || (r.cats[s.cat] || []).includes(s.sub)) &&
        (!q || (r.n + ' ' + r.by + ' ' + r.d + ' ' + Object.entries(r.cats).flat(2).join(' ')).toLowerCase().includes(q)),
      v = all.filter(hit);
    if (s.sort === 1) v.sort((a, b) => a.n.localeCompare(b.n));
    else if (s.sort === 2) v.sort((a, b) => String(b.new).localeCompare(String(a.new)));
    else v.sort((a, b) => howMany(b.dl) - howMany(a.dl));
    const m = v.find((r) => r.key === s.sel) || v[0];
    this.cur = m ? m.key : '';
    const busy = jobs.size,
      i = m ? st(m) : {};
    return {
      q: s.q,
      onQ: (e) =>
        this.setState({
          q: e.target.value,
        }),
      none: !v.length,
      nx: !all.length
        ? this.loaded
          ? 'The mod sites can’t be reached right now. Check your connection, then refresh.'
          : 'Getting the list of mods'
        : 'No mods match. Try another word or category.',
      fk: s.cat + '/' + s.sub + s.sort,
      filt: !!s.cat,
      cat: s.cat,
      barRef: this.barRef,
      barOut: () =>
        this.later(
          'hov',
          () =>
            this.setState({
              open: '',
            }),
          160,
        ),
      found: plural(v.length, 'mod'),
      away: this.away.map(([n]) => ({
        key: n,
        t: 'Open ' + n,
        go: () => A.quiet('open_link', 'https://' + n),
      })),
      picks: s.cat
        ? [''].concat(F[s.cat]).map((o) => ({
            key: o,
            t: o || 'All',
            on: s.sub === o,
            c: s.sub === o ? 'fp on' : 'fp',
            go: () =>
              this.setState({
                sub: o,
              }),
          }))
        : [],
      clear: () =>
        this.setState({
          cat: '',
          sub: '',
        }),
      sortLabel: ['Sort: Most popular', 'Sort: A to Z', 'Sort: Newest'][s.sort],
      sort: () =>
        this.setState({
          sort: (s.sort + 1) % 3,
        }),
      again: () => {
        A.quiet('refresh_shop');
        A.toast('Refreshing the list');
      },
      cats: Object.keys(F).map((t) => {
        const on = s.cat === t,
          open = s.open === t;
        return {
          key: t,
          t,
          on,
          ic: '#l-' + FICO[t],
          c: on ? 'fc on' : open ? 'fc hot' : 'fc',
          w: open ? 'fi open' : 'fi',
          low: 'All of these',
          all: () =>
            this.setState({
              cat: t,
              sub: '',
              open: '',
            }),
          open,
          m: open ? 'cm on' : 'cm',
          over: () => this.hover(t),
          leave: () =>
            this.later(
              'hov',
              () => {
                if (this.state.open === t)
                  this.setState({
                    open: '',
                  });
              },
              160,
            ),
          go: () =>
            this.setState(
              on && !s.sub
                ? {
                    cat: '',
                    sub: '',
                  }
                : {
                    cat: t,
                    sub: '',
                    open: t,
                  },
            ),
          subs: F[t].map((o) => {
            const so = on && s.sub === o;
            return {
              key: o,
              ic: '#f-' + (SUBI[o] || 'box'),
              c: so ? 'pi on' : 'pi',
              t: o,
              on: so,
              off: !so,
              n: all.filter((r) => (r.cats[t] || []).includes(o)).length,
              go: () =>
                this.setState({
                  cat: t,
                  sub: so ? '' : o,
                  open: '',
                }),
            };
          }),
        };
      }),
      mods: v.slice(0, 600).map((r) => ({
        key: r.key,
        n: r.n,
        d: r.d,
        dl: r.dl || '0',
        art: artOf(r),
        lbl: 'Show ' + r.n,
        c: m && r.key === m.key ? 'cd on' : 'cd',
        pick: () =>
          this.setState({
            sel: r.key,
          }),
        i: st(r),
      })),
      has: !!m,
      s: m
        ? {
            n: m.n,
            a: m.by || 'Not listed',
            k: Object.keys(m.cats)[0] || 'Miscellaneous',
            u: Object.values(m.cats).flat().slice(0, 2).join(', ') || 'Not listed',
            art: artOf(m),
            dl: m.dl || 'Not listed',
            z: m.z || 'Not listed',
            d: m.d,
            v: m.v || 'Not listed',
            w: m.new ? when(m.new) || m.new : 'Not listed',
            i,
            pics: s.pics.map((src) => ({
              key: src,
              src,
            })),
            more: m.more
              .filter(([, t]) => t)
              .map(([t, x], key) => ({
                key,
                t,
                x,
              })),
            sites: m.sites.map(([n, u]) => ({
              key: n,
              t: n,
              go: () => A.quiet('open_site', m.key, n),
            })),
          }
        : {
            i: {},
            pics: [],
            more: [],
            sites: [],
          },
      foot: busy
        ? 'Installing ' + plural(busy, 'mod')
        : plural(v.length, 'mod') + (s.cat ? ' in ' + (s.sub ? s.cat + ', ' + s.sub : s.cat) : ''),
    };
  }
}
