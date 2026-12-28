import { Icon } from '../components/Icon';
import { str } from '../lib/nx';
import type { Shown } from '../lib/page';

/* The narrow menu, for small windows and the RPF Manager. */
export function Rail({ v: { k } }: Shown) {
  return (
    <aside
      className={str`${k.slim} w-16 flex-none box-border px-2.5 py-3 bg-side border-r border-r-s4 flex flex-col items-center gap-1`}
      aria-label="Nyxara"
    >
      <div className="h-11 mb-2 grid place-items-center">
        <img className="block w-8 h-8 flex-none" src="assets/logo.png" alt="Nyxara logo" width="32" height="32" />
      </div>
      <a className={k.nav?.library?.r} aria-current={k.nav?.library?.a} href="#library" aria-label="Mods">
        <Icon name="grid" size={19} />
        <span>Mods</span>
      </a>
      <a className={k.nav?.profiles?.r} aria-current={k.nav?.profiles?.a} href="#profiles" aria-label="Profiles">
        <Icon name="user" size={19} />
        <span>Profiles</span>
      </a>
      <a className={k.nav?.conflicts?.r} aria-current={k.nav?.conflicts?.a} href="#conflicts" aria-label="Conflicts">
        <Icon name="tri" size={19} />
        <span>Conflicts</span>
      </a>
      <a className={k.nav?.browse?.r} aria-current={k.nav?.browse?.a} href="#browse" aria-label="Browse">
        <Icon name="compass" size={19} />
        <span>Browse</span>
      </a>
      <a className={k.nav?.game?.r} aria-current={k.nav?.game?.a} href="#game" aria-label="Game">
        <Icon name="pad" size={19} />
        <span>Game</span>
      </a>
      <a className={k.nav?.rpf?.r} aria-current={k.nav?.rpf?.a} href="#rpf" aria-label="RPF Manager">
        <Icon name="box" size={19} />
        <span>RPF Manager</span>
      </a>
      <a className={k.nav?.logs?.r} aria-current={k.nav?.logs?.a} href="#logs" aria-label="Logs">
        <Icon name="note" size={19} />
        <span>Logs</span>
      </a>
      <a className={k.nav?.settings?.r} aria-current={k.nav?.settings?.a} href="#settings" aria-label="Settings">
        <Icon name="cog" size={19} />
        <span>Settings</span>
      </a>
    </aside>
  );
}
