import { Page, ago, plural } from '../lib/page';

export /* ---------------------------------------------------------------- Profiles */
class ProfilesPage extends Page {
  [key: string]: any;
  constructor(app?: any) {
    super(app, {
      opened: false,
      name: '',
      copied: false,
      code: '',
      get: null,
      show: false,
    });
  }
  fetch = () => {
    const A = this.app,
      code = this.state.code.trim();
    if (!code) return;
    A.do('read_code', code)
      .then((r) =>
        A.ask(
          {
            t: 'Get ' + r.n + '?',
            x:
              (r.by ? 'Made by ' + r.by + '. ' : '') +
              'Nyxara gets the mods you don’t have from their own pages and checks each file. Only use codes from people you trust.',
            rows: r.rows.slice(0, 40).map((m) => ({
              n: m.n,
              w: m.have ? 'You have it' : m.from ? 'Download' : 'Only your friend has it',
            })),
            yes: 'Get profile',
          },
          () => {
            this.setState({
              code: '',
              show: true,
              get: {
                n: r.n,
                rows: r.rows,
                jobs: null,
                left: [],
              },
            });
            A.do('use_code', code)
              .then((g) =>
                this.setState({
                  get: {
                    n: g.n,
                    rows: r.rows,
                    jobs: g.jobs,
                    left: g.left,
                  },
                }),
              )
              .catch(() =>
                this.setState({
                  show: false,
                }),
              );
          },
        ),
      )
      .catch(() => {});
  };
  vals() {
    const s = this.state,
      S = this.s,
      A = this.app,
      d = s.get,
      live = d && d.jobs ? d.jobs.map((id) => A.jobs.get(id)).filter(Boolean) : [],
      left = d ? d.left : [],
      all = d ? d.rows.length : 1,
      busy = !!d && (!d.jobs || live.length > 0),
      share = !d || !d.jobs ? 0.04 : Math.max(0.04, 1 - live.reduce((a, j) => a + 1 - j.p / 100, 0) / all),
      names = new Map(live.map((j) => [j.n, j])),
      miss = new Map(left.map((x) => [x.n, x]));
    const dl = d
      ? {
          t: busy ? 'Getting ' + d.n : d.n + ' is ready to use',
          x: busy
            ? live[0]
              ? live[0].n + (live[0].x ? ', ' + live[0].x : '')
              : 'Looking for the mods'
            : left.length
              ? plural(left.length, 'mod') + ' couldn’t be fetched. Get ' + (left.length === 1 ? 'it' : 'them') + ' yourself.'
              : 'Everything in this code is installed.',
          p: Math.round(share * 100),
          s: busy ? share : 1,
          busy: busy && !!d.jobs,
          done: !busy,
          ul: 'Use this profile',
          stop: () => live.forEach((j) => A.quiet('stop_job', j.id)),
          close: () =>
            this.setState({
              show: false,
            }),
          use: () => {
            this.setState({
              show: false,
            });
            A.swap(d.n);
          },
          rows: d.rows.map((m, key) => {
            const j: any = names.get(m.n),
              x: any = miss.get(m.n);
            return {
              key,
              n: m.n,
              o: j && j.state === 'queued' ? 0.45 : 1,
              w: m.have
                ? 'You have it'
                : x
                  ? x.x
                  : j
                    ? j.state === 'queued'
                      ? 'Waiting'
                      : Math.floor(j.p) + '%'
                    : d.jobs
                      ? 'Done'
                      : 'Waiting',
            };
          }),
        }
      : {
          rows: [],
          s: 0,
        };
    const full = /^\s*NYX-\S{20,}/.test(s.code);
    return {
      code: s.code,
      onCode: (e) =>
        this.setState({
          code: e.target.value.trim(),
        }),
      codeKey: (e) => {
        if (e.key === 'Enter' && full) this.fetch();
      },
      noCode: !full,
      getIt: this.fetch,
      ring: full ? 'var(--a3)' : 'transparent',
      getc: s.show ? 'fold on' : 'fold',
      dl,
      imp: () =>
        A.quiet('open_profile').then(
          (r) =>
            r &&
            r.n &&
            A.toast(
              r.n + ' imported',
              r.missing ? plural(r.missing, 'mod') + ' in it ' + (r.missing === 1 ? 'isn’t' : 'aren’t') + ' installed here' : '',
            ),
        ),
      openNew: () =>
        this.setState({
          opened: !s.opened,
        }),
      newc: s.opened ? 'fold on' : 'fold',
      name: s.name,
      bad: !s.name.trim(),
      onName: (e) =>
        this.setState({
          name: e.target.value,
        }),
      from: [
        ['Nothing', false],
        ['Mods from ' + S.profile, true],
      ].map(([t, v]) => ({
        t,
        c: s.copied === v ? 'ch on' : 'ch',
        go: () =>
          this.setState({
            copied: v,
          }),
      })),
      create: (e) => {
        e.preventDefault();
        if (s.name.trim())
          A.make(s.name, s.copied ? S.profile : '', ' created').then(
            (n) =>
              n &&
              this.setState({
                opened: false,
                name: '',
                copied: false,
              }),
          );
      },
      list: S.profiles.map((p) => {
        const on = p.n === S.profile,
          n = p.n;
        return {
          key: n,
          n,
          x: (p.on ? plural(p.on, 'mod') + ' on. ' : 'No mods on. ') + (p.last ? 'Last played ' + ago(p.last) + '.' : 'Never played.'),
          art: 'im cover ' + p.a,
          on,
          off: !on,
          c: on ? 'cd on' : 'cd',
          use: () => A.swap(n),
          img: p.img,
          share: () => A.share(n),
          file: () => A.quiet('save_profile', n).then((f) => f && A.toast('Profile saved', f)),
          pic: () => A.photo(n),
          nop: () => A.noPic(n),
          dup: () => A.make(n + ' copy', n, ' created'),
          ren: () => A.pren(n),
          del: () => A.pdel(n),
        };
      }),
      foot: plural(S.profiles.length, 'profile') + ', using ' + S.profile,
    };
  }
}
