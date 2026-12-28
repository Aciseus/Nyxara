import { api } from '../lib/api';
import { Page, artOf, ease, plural, when } from '../lib/page';

export /* ---------------------------------------------------------------- Mods */
class LibraryPage extends Page {
  [key: string]: any;
  constructor(app?: any) {
    super(app, {
      sel: '',
      q: '',
      tab: 'All',
      cat: '',
    });
  }
  view() {
    return this.s.mods.length ? 'library' : 'empty';
  }
  listRef = (el?: any) => {
    this.list = el;
  };
  mount() {
    this.was = this.tops();
  }
  unmount() {
    if (this.endDrag) this.endDrag();
  }
  tops = () => {
    const m = new Map();
    if (this.list) {
      const b = this.list.getBoundingClientRect().top - this.list.scrollTop;
      this.list.querySelectorAll('tr[data-id]').forEach((r) => m.set(r.dataset.id, [r.getBoundingClientRect().top - b, r]));
    }
    return m;
  };
  /* Rows that changed place glide there. */
  updated() {
    const hold = this.from;
    this.from = null;
    if (this.settle) {
      const f = this.settle;
      this.settle = null;
      f();
    }
    if (this.endDrag) return;
    const now = this.tops(),
      was = hold || this.was;
    if (was && was.size && this.list && !this.app.still() && [...now.keys()].join('\n') !== [...this.was.keys()].join('\n')) {
      const z = this.list.getBoundingClientRect().height / this.list.offsetHeight || 1;
      now.forEach(([y, r], id) => {
        const p = was.get(id),
          dy = p ? (p[0] - y) / z : 0;
        if (!p)
          r.animate(
            [
              {
                opacity: 0,
              },
              {
                opacity: 1,
              },
            ],
            {
              duration: 420,
              easing: 'ease',
            },
          );
        else if (Math.abs(dy) > 1)
          r.animate(
            [
              {
                transform: 'translateY(' + dy + 'px)',
              },
              {
                transform: 'none',
              },
            ],
            {
              duration: 460,
              easing: ease,
            },
          );
      });
    }
    this.was = now;
  }
  onKey = (e?: any) => {
    const tag = e.target && e.target.tagName;
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'f') {
      const i = this.app.rootEl.querySelector('[data-search]');
      if (i) {
        e.preventDefault();
        i.focus();
      }
    } else if (e.key === ' ' && !e.repeat && !/^(INPUT|BUTTON|A)$/.test(tag) && this.app.mod(this.state.sel)) {
      e.preventDefault();
      this.app.turn(this.state.sel);
    }
  };
  shown = () => {
    const s = this.state,
      q = s.q.trim().toLowerCase();
    return this.s.mods.filter(
      (m) =>
        (!q || (m.n + ' ' + m.by + ' ' + m.k).toLowerCase().includes(q)) &&
        (!s.cat || m.k === s.cat) &&
        (s.tab === 'All' ||
          (s.tab === 'Enabled' && m.on) ||
          (s.tab === 'Conflicts' && (m.flag === 'wins' || m.flag === 'loses')) ||
          (s.tab === 'Incompatible' && (m.flag === 'odd' || m.flag === 'wait'))),
    );
  };
  move = (id?: any, to?: any) => {
    const v = this.shown().map((m) => m.id),
      from = v.indexOf(id);
    to = Math.max(0, Math.min(v.length - 1, to));
    if (to === from) return false;
    const all = this.app.entries(),
      me = all.find((e) => e.id === id),
      w = v.filter((x) => x !== id),
      next = w[to],
      o = all.filter((e) => e.id !== id);
    o.splice(next === undefined ? o.findIndex((e) => e.id === w[w.length - 1]) + 1 : o.findIndex((e) => e.id === next), 0, me);
    this.app.edit(o, this.app.mod(id).n + ' moved', 'It now loads at place ' + (o.indexOf(me) + 1) + '.');
    return true;
  };
  grab = (id?: any) => (e) => {
    if (e.button) return;
    e.preventDefault();
    e.stopPropagation();
    if (this.endDrag) this.endDrag();
    const row = e.currentTarget.closest('tr'),
      rows = [...row.parentNode.querySelectorAll('tr[data-id]')],
      from = rows.indexOf(row),
      hh = row.offsetHeight,
      z = row.getBoundingClientRect().height / hh || 1,
      y0 = e.clientY,
      sc0 = this.list.scrollTop;
    let to = from,
      y = y0;
    e.currentTarget.focus({
      preventScroll: true,
    });
    row.classList.add('lift');
    rows.forEach((r) => {
      if (r !== row) r.style.transition = 'transform .2s cubic-bezier(.2,.8,.2,1)';
    });
    const put = () => {
      const d = (y - y0) / z + this.list.scrollTop - sc0;
      row.style.transform = 'translateY(' + d + 'px)';
      to = Math.max(0, Math.min(rows.length - 1, from + Math.round(d / hh)));
      rows.forEach((r, i) => {
        if (r !== row)
          r.style.transform = i > from && i <= to ? 'translateY(' + -hh + 'px)' : i < from && i >= to ? 'translateY(' + hh + 'px)' : '';
      });
    };
    const mv = (v?: any) => {
        y = v.clientY;
        put();
      },
      roll = setInterval(() => {
        const b = this.list.getBoundingClientRect(),
          up = b.top + 60 - y,
          dn = y - b.bottom + 50;
        if (up > 0) this.list.scrollTop -= Math.min(16, up / 3);
        else if (dn > 0) this.list.scrollTop += Math.min(16, dn / 3);
        else return;
        put();
      }, 16);
    const up = (v?: any) => {
      this.from = this.tops();
      this.endDrag();
      row.classList.remove('lift');
      rows.forEach((r) => {
        r.style.transition = r.style.transform = '';
      });
      if (v.type === 'pointercancel' || !this.move(id, to)) {
        const f = this.from.get(id),
          n = row.getBoundingClientRect().top - this.list.getBoundingClientRect().top + this.list.scrollTop;
        this.from = null;
        if (f && !this.app.still())
          row.animate(
            [
              {
                transform: 'translateY(' + (f[0] - n) / z + 'px)',
              },
              {
                transform: 'none',
              },
            ],
            {
              duration: 260,
              easing: ease,
            },
          );
      }
      this.setState({
        sel: id,
      });
    };
    this.endDrag = () => {
      clearInterval(roll);
      window.removeEventListener('pointermove', mv);
      window.removeEventListener('pointerup', up);
      window.removeEventListener('pointercancel', up);
      this.endDrag = null;
    };
    window.addEventListener('pointermove', mv);
    window.addEventListener('pointerup', up);
    window.addEventListener('pointercancel', up);
  };
  nudge = (id?: any) => (e) => {
    const d = e.key === 'ArrowUp' ? -1 : e.key === 'ArrowDown' ? 1 : 0;
    if (!d) return;
    e.preventDefault();
    if (this.move(id, this.shown().findIndex((m) => m.id === id) + d)) {
      this.setState({
        sel: id,
      });
      this.settle = () => {
        const r = this.list.querySelector('tr[data-id="' + CSS.escape(id) + '"] .gr');
        if (r) r.focus();
      };
    }
  };
  update = (id?: any) => {
    const A = this.app,
      m = A.mod(id);
    A.setK({
      menu: '',
    });
    A.toast('Looking for an update', m.n, {
      id: 'ua',
      load: true,
    });
    api('check_mod', id)
      .then((r) => {
        A.drop('ua');
        if (!r.latest)
          return A.ask(
            {
              t: 'No newer version to find',
              x: r.why || 'This mod has no page or project that Nyxara can check.',
              yes: m.page ? 'Open its page' : 'OK',
              info: !m.page,
              no: 'Close',
            },
            m.page ? () => A.quiet('open_page', id) : null,
          );
        if (!r.update) return A.toast(m.n + ' is up to date', m.v ? 'Version ' + m.v : '');
        const get = (n?: any) => A.quiet('update_mod', id, n).then((j) => j && A.toast('Updating ' + m.n, 'You can keep using Nyxara.'));
        if (r.files.length > 1)
          return A.ask(
            {
              t: 'Update ' + m.n + ' to ' + r.latest + '?',
              x: 'Choose the file that fits.',
              opts: r.files.map((f) => f.n),
              yes: 'Update',
            },
            (v) => get(r.files.findIndex((f) => f.n === v)),
          );
        A.ask(
          {
            t: 'Update ' + m.n + ' to ' + r.latest + '?',
            x: (r.notes || '').replace(/^#+ /gm, '').slice(0, 900) || 'You have version ' + m.v + '. You can go back later.',
            yes: 'Update',
          },
          () => get(0),
        );
      })
      .catch((why) => {
        A.drop('ua');
        A.wrong(why);
      });
  };
  updateAll = () => {
    const A = this.app,
      n = this.s.mods.length;
    A.setK({
      menu: '',
    });
    A.toast('Checking ' + plural(n, 'mod') + ' for updates', '', {
      id: 'ua',
      load: true,
    });
    api('check_mods')
      .then((r) => {
        const ids = Object.keys(this.s.updates);
        if (!ids.length)
          return A.toast(r.failed.length ? 'Some mods couldn’t be checked' : 'All mods are up to date', r.failed.slice(0, 3).join(', '), {
            id: 'ua',
            kind: r.failed.length ? 'warn' : 'ok',
          });
        A.drop('ua');
        A.ask(
          {
            t: plural(ids.length, 'mod update') + ' ready',
            x: 'The versions you have now are kept, so you can go back.',
            rows: ids.slice(0, 8).map((id) => ({
              n: A.mod(id) ? A.mod(id).n : id,
              w: this.s.updates[id],
            })),
            yes: 'Update all',
          },
          () =>
            ids.forEach((id) =>
              A.quiet('check_mod', id).then((c) => (c && c.files.length > 1 ? this.update(id) : A.quiet('update_mod', id, 0))),
            ),
        );
      })
      .catch((why) => {
        A.drop('ua');
        A.wrong(why);
      });
  };
  make = () => {
    const A = this.app;
    A.setK({
      menu: '',
    });
    A.ask(
      {
        t: 'Make a mod',
        x: 'Give it a name. Then choose the files it puts into the game.',
        input: '',
        lab: 'Name',
        yes: 'Choose files',
      },
      (v) => A.quiet('make_mod', v.trim(), true),
    );
  };
  /* Name, picture and description come from the mod's page. This finds that page when the file name doesn't give it away. */
  page = (m?: any) => {
    const A = this.app,
      none = 'None of these';
    A.ask(
      {
        t: 'Which mod is ' + m.n + '?',
        x: 'Type its name as the mod site has it, or paste the address of its page.',
        input: m.n,
        lab: 'Name or address',
        yes: 'Search',
      },
      (v) =>
        A.quiet('find_page', m.id, v).then((l) => {
          if (!l) return;
          if (!l.length)
            return A.ask(
              {
                t: 'No page found',
                x: 'The mod sites in Browse have nothing under that name.',
                yes: 'Search again',
                no: 'Close',
              },
              () => this.page(m),
            );
          A.ask(
            {
              t: 'Which page is it?',
              x: 'Nyxara shows the name, picture and description from there.',
              opts: l.map((r) => r.n).concat(none),
              yes: 'Use this page',
            },
            (pick) => {
              const r = l.find((q) => q.n === pick);
              A.quiet('link_page', m.id, r ? r.key : '').then((ok) => ok && A.toast(r ? 'Page found' : 'No page is used', r ? r.n : m.n));
            },
          );
        }),
    );
  };
  acts = (m?: any) => {
    const A = this.app,
      go = (f?: any) => () => {
        A.setK({
          menu: '',
        });
        f();
      },
      l = [
        {
          t: 'Look for an update',
          go: go(() => this.update(m.id)),
        },
        {
          t: m.page ? 'Choose another page' : 'Find its page',
          go: go(() => this.page(m)),
        },
        {
          t: 'Change category',
          go: go(() =>
            A.ask(
              {
                t: 'Category of ' + m.n,
                x: '',
                opts: this.s.cats,
                yes: 'Save',
              },
              (v) => A.quiet('set_category', m.id, v),
            ),
          ),
        },
      ];
    if (m.config.length)
      l.push({
        t: 'Edit its settings file',
        go: go(() =>
          m.config.length === 1
            ? A.quiet('edit_config', m.id, m.config[0])
            : A.ask(
                {
                  t: 'Which settings file?',
                  x: '',
                  opts: m.config,
                  yes: 'Open',
                },
                (v) => A.quiet('edit_config', m.id, v),
              ),
        ),
      });
    if (m.back)
      l.push({
        t: 'Go back to the earlier version',
        go: go(() => A.quiet('go_back', m.id).then((v) => v && A.toast('Back to version ' + v, m.n))),
      });
    l.push(
      {
        t: m.pinned ? 'Allow updates again' : 'Keep this version',
        go: go(() =>
          A.quiet('pin_mod', m.id, !m.pinned).then(() => A.toast(m.pinned ? 'Updates are allowed again' : 'This version is kept', m.n)),
        ),
      },
      {
        t: 'Save as a zip to share',
        go: go(() => A.quiet('share_mod', m.id).then((f) => f && A.toast('Saved', f))),
      },
    );
    return l.map((x, key) => ({
      ...x,
      key,
    }));
  };
  vals() {
    const A = this.app,
      s = this.state,
      S = this.s,
      all = S.mods,
      v = this.shown(),
      n = (f?: any) => all.filter(f).length,
      m = A.mod(s.sel) || all[0],
      on = n((x) => x.on),
      errs = S.issues.filter((i) => i.level === 'error').length,
      warns = S.issues.filter((i) => i.level === 'warn').length + S.conflicts.filter((c) => c.state === 'open').length;
    const close = (f?: any) => () => {
        A.setK({
          menu: '',
        });
        f();
      },
      word: any = {
        wins: 1,
        loses: 1,
      };
    return {
      hero: 'art/AppArt' + S.heroes[0],
      big: A.state.k.hot ? 'Let go to add the file' : 'Your mod library is empty',
      add: A.add,
      tabs: [
        ['All', all.length],
        ['Enabled', on],
        ['Conflicts', n((x) => word[x.flag])],
        ['Incompatible', n((x) => x.flag === 'odd' || x.flag === 'wait')],
      ].map(([t, c]) => ({
        t,
        n: c,
        on: s.tab === t,
        b: s.tab === t ? 'var(--s5)' : 'transparent',
        k: s.tab === t ? 'var(--tx)' : 'var(--mid)',
        go: () =>
          this.setState({
            tab: t,
          }),
      })),
      q: s.q,
      has: !!s.q,
      clr: () =>
        this.setState({
          q: '',
        }),
      onQ: (e) =>
        this.setState({
          q: e.target.value,
        }),
      reset: () =>
        this.setState({
          q: '',
          cat: '',
          tab: 'All',
        }),
      cat: s.cat || 'All categories',
      cats: [''].concat(S.cats).map((t) => ({
        key: t,
        t: t || 'All categories',
        on: s.cat === t,
        go: () => {
          this.setState({
            cat: t,
          });
          A.setK({
            menu: '',
          });
        },
      })),
      listRef: this.listRef,
      box: 'sc' + (this.o.size === 'Compact' ? ' small' : '') + (this.o.art ? '' : ' noart'),
      sort: () => {
        const old = A.entries();
        A.quiet('sort_mods').then((c) =>
          c
            ? A.toast('Load order sorted', plural(c, 'mod') + ' moved', {
                undo: () => A.do('set_mods', old).then(() => A.toast('Change undone', 'Load order sorted')),
              })
            : c === 0 && A.toast('Already in the best order', 'Nothing needed to move.'),
        );
      },
      folder: close(() => A.quiet('open_folder', S.game.mods ? 'mods' : 'library')),
      updAll: this.updateAll,
      make: this.make,
      hand: close(() =>
        A.go('game', () => {
          A.page('game').look();
        }),
      ),
      broken: close(() => A.broken('start')),
      canUndo: S.undo,
      undoDep: close(() => A.quiet('undo_deploy').then(() => A.toast('Back to how it was before', 'The last deploy was undone.'))),
      clean: close(() =>
        A.ask(
          {
            t: 'Take all mods out of the game?',
            x: 'Nyxara removes every file it added and puts the original files back. Your mods stay in this list.',
            yes: 'Take them out',
          },
          () =>
            A.quiet('clean_game').then(
              (c) => c !== undefined && A.toast('The game is clean', plural(c, 'file') + ' taken out. Deploy to put your mods back.'),
            ),
        ),
      ),
      wipe: () => {
        if (all.length) A.gone(all.map((x) => x.id));
      },
      rows: v.map((x) => {
        const f = x.flag,
          up = S.updates[x.id];
        return {
          key: x.id,
          id: x.id,
          n: x.n,
          k: x.k,
          vz: [x.v, x.z].filter(Boolean).join(', '),
          o: x.o,
          on: x.on,
          art: artOf(x),
          c: 'mr' + (m && x.id === m.id ? ' on' : x.on ? '' : ' off'),
          sw: x.on ? 'sw on' : 'sw',
          lab: 'Turn on ' + x.n,
          mv: 'Move ' + x.n + '. Drag, or use the up and down arrow keys',
          flag: !!f,
          fw: f ? 500 : 400,
          sc: f ? '' : 'sb',
          st: f ? x.st : up ? 'Version ' + up.replace(/^v/i, '') + ' is out' : x.st,
          pick: () =>
            this.setState({
              sel: x.id,
            }),
          turn: (e) => {
            e.stopPropagation();
            A.turn(x.id);
          },
          grab: this.grab(x.id),
          nudge: this.nudge(x.id),
        };
      }),
      zero: !all.length,
      none: !!all.length && !v.length,
      sel: !!m,
      s: m
        ? {
            n: m.n,
            v: [m.v, m.z, m.by && 'by ' + m.by].filter(Boolean).join(', '),
            d: m.d,
            when: 'Installed on ' + when(m.when) + (m.src ? '. New versions come from ' + m.src : '') + '.',
            why: m.why,
            pl: m.page ? 'Mod page' : 'Find its page',
            page: () => (m.page ? A.quiet('open_page', m.id) : this.page(m)),
            art: artOf(m),
            files: m.files
              .slice(0, 60)
              .map((f) => ({
                key: f.n,
                n: f.n,
                x: f.x,
                flag: f.flag,
                k: f.flag ? 'var(--tx)' : 'var(--mid)',
              }))
              .concat(
                m.files.length > 60
                  ? [
                      {
                        key: '…',
                        n: 'And ' + (m.files.length - 60) + ' more',
                        x: '',
                        k: 'var(--mid)',
                      },
                    ]
                  : [],
              ),
            clash: !!word[m.flag],
            odd: m.flag === 'odd',
            help: m.flag === 'wait' && !!m.fix && m.fix !== 'deploy',
            helpT:
              {
                hook: 'Get ViceHook',
                starter: 'Get the ViceHook loader',
                runner: 'Choose your launcher',
                runtime: 'Get it from Microsoft',
                folder: 'Check your folders',
              }[m.fix] || 'Fix this',
            helpGo: () => (m.fix === 'folder' ? A.go('folders') : m.fix === 'archives' ? A.go('rpf') : A.quiet('fix', m.fix)),
            plain: !m.flag || (m.flag === 'wait' && (!m.fix || m.fix === 'deploy')),
            tl: m.on ? 'Turn off' : 'Turn on',
            turn: () => A.turn(m.id),
            fix: () => (m.code === 'dep-order' ? A.quiet('sort_mods') : this.update(m.id)),
            open: () => A.quiet('open_mod', m.id),
            gd: m.good,
            gl: m.good ? 'Works for me' : 'Mark as working',
            good: () =>
              A.quiet('mark_good', m.id, !m.good).then(() =>
                A.toast(
                  m.good ? 'Mark removed' : m.n + ' marked as working',
                  m.good ? m.n : 'Nyxara remembers this for your game version.',
                ),
              ),
            rm: () => A.gone([m.id]),
            acts: this.acts(m),
          }
        : {},
      foot: A.state.k.hot
        ? 'Let go to add the file'
        : on + ' of ' + plural(all.length, 'mod') + ' on, ' + plural(errs, 'error') + ', ' + plural(warns, 'warning'),
    };
  }
}
