import { api } from '../lib/api';
import { Page, ago, bytes, clock, plural } from '../lib/page';
import { cut } from './folders';

export /* ---------------------------------------------------------------- Game */
class GamePage extends Page {
  [key: string]: any;
  constructor(app?: any) {
    super(app, {
      busy: false,
      hand: null,
      cache: 0,
      hb: false,
    });
  }
  mount() {
    api('cache_size')
      .then((cache) =>
        this.setState({
          cache,
        }),
      )
      .catch(() => {});
    this.look();
  }
  look = () => {
    if (this.state.hb) return;
    this.setState({
      hb: true,
    });
    api('by_hand')
      .then((hand) =>
        this.setState({
          hand,
          hb: false,
        }),
      )
      .catch(() =>
        this.setState({
          hb: false,
        }),
      );
  };
  check = () => {
    const A = this.app;
    this.setState({
      busy: true,
    });
    A.do('check_game')
      .then((r) => {
        if (r.first) return A.toast('Your clean game is recorded', plural(r.n, 'file') + '. Next time Nyxara can tell what changed.');
        if (!r.n) return A.toast('All game files are fine', 'Nothing was missing or damaged.');
        A.ask(
          {
            t: plural(r.n, 'file') + (r.n === 1 ? ' is' : ' are') + ' different',
            x: 'If the game was updated, record it as the new clean version. If not, repair it with the program you got the game from.',
            rows: r.rows.slice(0, 60),
            yes: 'Record as clean',
            no: 'Close',
          },
          () => A.quiet('record_game').then((n) => n !== undefined && A.toast('Your clean game is recorded', plural(n, 'file'))),
        );
      })
      .catch(() => {})
      .then(() =>
        this.setState({
          busy: false,
        }),
      );
  };
  vals() {
    const A = this.app,
      s = this.state,
      g = this.s.game,
      S = this.s,
      o: any = {},
      O = this.o,
      flip = (k?: any, on?: any, off?: any) => {
        o[k] = {
          on: O[k],
          c: O[k] ? 'sw on' : 'sw',
          go: () => A.opt(k, !O[k], O[k] ? off : on, 'Used the next time you launch.'),
        };
      };
    flip('border', 'Borderless window is on', 'Borderless window is off');
    flip('close', 'Nyxara will go to the tray after launch', 'Nyxara stays open after launch');
    flip('away', 'Mods are taken out after playing', 'Mods stay in the game after playing');
    flip('hold', 'Scripts are held back after a game update', 'Scripts are no longer held back');
    const hook = S.mods.find((m) => m.files.some((f) => /(^|\/)vicehook\.dll$/i.test(f.n))),
      folder = g.mods,
      hand = (s.hand || []).slice(0, 80),
      act = (h1?: any, w?: any, t?: any) => () =>
        A.quiet('hand_do', h1.key, w).then(() => {
          A.toast(t, h1.n);
          this.look();
        });
    return {
      o,
      hero: 'art/AppArt' + S.heroes[1],
      ver: g.ready
        ? [g.version ? 'Version ' + g.version : 'Version not listed', g.store ? 'from ' + g.store : ''].filter(Boolean).join(', ')
        : 'No game folder yet',
      dir: g.dir || 'Choose the folder with game_scarlett_master.exe in it.',
      chdir: () => A.quiet('choose_game').then((ok) => ok && A.toast('Game folder changed', this.s.game.dir)),
      v: {
        w: s.busy ? '100%' : '0%',
        p: s.busy ? 50 : 0,
        busy: s.busy || !g.ready,
        l: s.busy ? 'Checking' : g.checked ? 'Check again' : 'Check files',
        x: s.busy
          ? 'Checking every file. You can keep using Nyxara.'
          : !g.checked
            ? 'Compares every file with a clean copy of the list'
            : g.broken
              ? plural(g.broken, 'file') + ' changed. Checked ' + ago(g.checked) + '.'
              : 'All files are fine. Checked ' + ago(g.checked) + '.',
        go: this.check,
      },
      ln: g.runner ? g.name || cut(g.runner)[1] : 'Choose the program that runs your game',
      lgo: () => A.quiet('choose_runner').then((ok) => ok && A.toast('Launcher changed', this.s.game.name)),
      ms: hook
        ? {
            ok: hook.on,
            no: !hook.on,
            x: hook.on ? 'ViceHook ' + hook.v + ' is on' : 'ViceHook is installed but switched off',
            l: 'Turn on',
            go: () => A.turn(hook.id, true),
          }
        : {
            ok: false,
            no: true,
            x: 'Most mods need ViceHook to load',
            l: 'Get ViceHook',
            go: () => A.quiet('fix', 'hook'),
          },
      fsx: bytes(g.free) + ' free where your mods go',
      fsok: g.free > 2 * 1024 ** 3,
      fslow: g.free <= 2 * 1024 ** 3,
      cx: s.cache ? bytes(s.cache) + '. Clearing it can fix graphics problems.' : 'Nothing to clear',
      chas: s.cache > 0,
      cclr: () =>
        A.quiet('clear_cache').then((n) => {
          if (n !== undefined) {
            this.setState({
              cache: 0,
            });
            A.toast('Cache cleared', bytes(n) + ' freed. The next start takes longer.');
          }
        }),
      nob: !g.backups.length,
      backs: g.backups.map((b) => ({
        key: b.id,
        t: clock(b.t),
        x: b.x + (b.now ? '. In use now' : ''),
        res: () =>
          A.ask(
            {
              t: 'Go back to this version?',
              x: b.x + '.\n\nOnly the game program itself is replaced. The one you have now is backed up first.',
              yes: 'Restore',
              danger: true,
            },
            () => A.quiet('restore_backup', b.id).then(() => A.toast('Backup restored', b.x)),
          ),
        del: () =>
          A.ask(
            {
              t: 'Delete this backup?',
              x: b.x + '.\n\nYou won’t be able to go back to this version.',
              yes: 'Delete backup',
              danger: true,
            },
            () => A.quiet('delete_backup', b.id).then(() => A.toast('Backup deleted', b.x)),
          ),
      })),
      bk: () => {
        if (!g.ready)
          return A.toast('Choose your game folder first', '', {
            kind: 'warn',
          });
        A.toast('Making a backup', '', {
          id: 'bk',
          load: true,
        });
        api('backup_now')
          .then((n) =>
            A.toast(
              n ? 'Backup made' : 'You already have this one',
              n ? 'You can restore it any time.' : 'This version of the game program is backed up.',
              {
                id: 'bk',
              },
            ),
          )
          .catch((why) => {
            A.drop('bk');
            A.wrong(why);
          });
      },
      hlook: this.look,
      hno: !!s.hand && !hand.length,
      hand: hand.map((x) => ({
        key: x.key,
        n: x.n,
        w: x.where + ', ' + x.z + '. ' + x.x,
        ok: x.ok,
        add: act(x, 'add', 'Added to your mods'),
        away: act(x, 'away', 'Moved out of the game'),
        keep: act(x, 'keep', 'Left where it is'),
      })),
      foot: plural(g.backups.length, 'backup'),
    };
  }
}
