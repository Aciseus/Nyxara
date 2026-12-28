import { Icon } from '../components/Icon';
import { keyOf, str } from '../lib/nx';
import { at } from '../lib/api';
import type { Shown } from '../lib/page';

/* The menu on the left. */
export function Side({ v: { k } }: Shown) {
  return (
    <aside className="full flex-[0_0_236px] box-border px-3.5 pt-4.5 pb-3.5 bg-side flex flex-col gap-5.5">
      <div className="flex items-center gap-2.5 px-2 py-0 text-[18px] font-semibold tracking-[-0.02em]">
        <img className="block w-8 h-8 flex-none" src="assets/logo.png" alt="Nyxara logo" width="32" height="32" />
        Nyxara
      </div>
      <div className="pf" data-mn="1">
        <button className="pfb" type="button" aria-label="Switch profile" aria-expanded={k.m?.prof} onClick={k.tg?.prof}>
          <span className={k.pfa} aria-hidden="true">
            {k.pfi}
            {k.pfg ? <img src={at(k.pfg)} alt="" /> : null}
          </span>
          <span className="pft">
            <b>{k.p}</b>
            <span>{k.pfx}</span>
          </span>
          <svg
            className="flex-none"
            aria-hidden="true"
            width="16"
            height="16"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            strokeWidth="1.75"
            strokeLinecap="round"
            strokeLinejoin="round"
          >
            <path d="m7 15 5 5 5-5" /> <path d="m7 9 5-5 5 5" />
          </svg>
        </button>
        <button
          className="pfm"
          type="button"
          aria-label="Profile options"
          title="Profile options"
          aria-expanded={k.m?.pact}
          onClick={k.tg?.pact}
        >
          <svg
            className="flex-none"
            aria-hidden="true"
            width="18"
            height="18"
            viewBox="0 0 24 24"
            fill="none"
            stroke="currentColor"
            strokeWidth="2"
            strokeLinecap="round"
            strokeLinejoin="round"
          >
            <circle cx="12" cy="12" r="1" /> <circle cx="19" cy="12" r="1" /> <circle cx="5" cy="12" r="1" />
          </svg>
        </button>
        <div className={str`${k.mc?.prof} left-0 right-0 top-16`}>
          {(k.profs || []).map((p: any, i: number) => (
            <button key={keyOf(p, i)} className={p.c} type="button" onClick={p.go}>
              <span className={p.a} aria-hidden="true">
                {p.i}
                {p.g ? <img src={at(p.g)} alt="" /> : null}
              </span>
              <span className="pft">
                <b>{p.t}</b>
                <span>{p.x}</span>
              </span>
              {p.on ? (
                <svg
                  className="flex-none"
                  aria-hidden="true"
                  width="16"
                  height="16"
                  viewBox="0 0 24 24"
                  fill="none"
                  stroke="currentColor"
                  strokeWidth="2.4"
                  strokeLinecap="round"
                  strokeLinejoin="round"
                >
                  <path d="M20 6 9 17l-5-5" />
                </svg>
              ) : null}
            </button>
          ))}
          <div className="pfs" />
          <button className="mi" type="button" onClick={k.pnew}>
            <svg
              className="flex-none"
              aria-hidden="true"
              width="17"
              height="17"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              strokeWidth="1.75"
              strokeLinecap="round"
              strokeLinejoin="round"
            >
              <path d="M5 12h14" /> <path d="M12 5v14" />
            </svg>
            New profile
          </button>
        </div>
        <div className={str`${k.mc?.pact} left-0 right-0 top-16`}>
          <button className="mi" type="button" onClick={k.pren}>
            <svg
              className="flex-none"
              aria-hidden="true"
              width="17"
              height="17"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              strokeWidth="1.75"
              strokeLinecap="round"
              strokeLinejoin="round"
            >
              <path d="M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z" />{' '}
              <path d="m15 5 4 4" />
            </svg>
            Rename
          </button>
          <button className="mi" type="button" onClick={k.ppic}>
            <svg
              className="flex-none"
              aria-hidden="true"
              width="17"
              height="17"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              strokeWidth="1.75"
              strokeLinecap="round"
              strokeLinejoin="round"
            >
              <path d="M10.3 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2v10l-3.1-3.1a2 2 0 0 0-2.814.014L6 21" />{' '}
              <path d="m14 19.5 3-3 3 3" /> <path d="M17 22v-5.5" /> <circle cx="9" cy="9" r="2" />
            </svg>
            Change picture
          </button>
          {k.phas ? (
            <button className="mi" type="button" onClick={k.pnop}>
              <svg
                className="flex-none"
                aria-hidden="true"
                width="17"
                height="17"
                viewBox="0 0 24 24"
                fill="none"
                stroke="currentColor"
                strokeWidth="1.75"
                strokeLinecap="round"
                strokeLinejoin="round"
              >
                <line x1="2" x2="22" y1="2" y2="22" /> <path d="M10.41 10.41a2 2 0 1 1-2.83-2.83" />{' '}
                <line x1="13.5" x2="6" y1="13.5" y2="21" /> <line x1="18" x2="21" y1="12" y2="15" />{' '}
                <path d="M3.59 3.59A2 2 0 0 0 3 5v14a2 2 0 0 0 2 2h14c.55 0 1.052-.22 1.41-.59" /> <path d="M21 15V5a2 2 0 0 0-2-2H9" />
              </svg>
              Remove picture
            </button>
          ) : null}
          <button className="mi" type="button" onClick={k.pdup}>
            <svg
              className="flex-none"
              aria-hidden="true"
              width="17"
              height="17"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              strokeWidth="1.75"
              strokeLinecap="round"
              strokeLinejoin="round"
            >
              <rect width="14" height="14" x="8" y="8" rx="2" ry="2" /> <path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2" />
            </svg>
            Duplicate
          </button>
          <button className="mi" type="button" onClick={k.pshare}>
            <svg
              className="flex-none"
              aria-hidden="true"
              width="17"
              height="17"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              strokeWidth="1.75"
              strokeLinecap="round"
              strokeLinejoin="round"
            >
              <circle cx="18" cy="5" r="3" /> <circle cx="6" cy="12" r="3" /> <circle cx="18" cy="19" r="3" />{' '}
              <line x1="8.59" x2="15.42" y1="13.51" y2="17.49" /> <line x1="15.41" x2="8.59" y1="6.51" y2="10.49" />
            </svg>
            Share with a code
          </button>
          {k.pmg ? (
            <>
              <div className="pfs" />
              <a className="mi" href="#profiles">
                <svg
                  className="flex-none"
                  aria-hidden="true"
                  width="17"
                  height="17"
                  viewBox="0 0 24 24"
                  fill="none"
                  stroke="currentColor"
                  strokeWidth="1.75"
                  strokeLinecap="round"
                  strokeLinejoin="round"
                >
                  <path d="M14 17H5" /> <path d="M19 7h-9" /> <circle cx="17" cy="17" r="3" /> <circle cx="7" cy="7" r="3" />
                </svg>
                Manage profiles
              </a>
            </>
          ) : null}
        </div>
      </div>
      <div className="flex flex-col gap-0.5">
        <div className="px-3 pt-0 pb-1.5 text-[12px] text-mid">Library</div>
        <a className={k.nav?.library?.c} aria-current={k.nav?.library?.a} href="#library">
          <Icon name="grid" size={19} />
          <span className="flex-1">Mods</span>
          <span className="text-[13px] tabular-nums">{k.nm}</span>
        </a>
        <a className={k.nav?.profiles?.c} aria-current={k.nav?.profiles?.a} href="#profiles">
          <Icon name="user" size={19} />
          <span className="flex-1">Profiles</span>
          <span className="text-[13px] tabular-nums" />
        </a>
        <a className={k.nav?.conflicts?.c} aria-current={k.nav?.conflicts?.a} href="#conflicts">
          <Icon name="tri" size={19} />
          <span className="flex-1">Conflicts</span>
          <span className="text-[13px] tabular-nums">{k.nc}</span>
        </a>
        <a className={k.nav?.browse?.c} aria-current={k.nav?.browse?.a} href="#browse">
          <Icon name="compass" size={19} />
          <span className="flex-1">Browse</span>
          <span className="text-[13px] tabular-nums">{k.nu}</span>
        </a>
      </div>
      <div className="flex flex-col gap-0.5">
        <div className="px-3 pt-0 pb-1.5 text-[12px] text-mid">Tools</div>
        <a className={k.nav?.game?.c} aria-current={k.nav?.game?.a} href="#game">
          <Icon name="pad" size={19} />
          <span className="flex-1">Game</span>
          <span className="text-[13px] tabular-nums" />
        </a>
        <a className={k.nav?.rpf?.c} aria-current={k.nav?.rpf?.a} href="#rpf">
          <Icon name="box" size={19} />
          <span className="flex-1">RPF Manager</span>
          <span className="text-[13px] tabular-nums" />
        </a>
        <a className={k.nav?.logs?.c} aria-current={k.nav?.logs?.a} href="#logs">
          <Icon name="note" size={19} />
          <span className="flex-1">Logs</span>
          <span className="text-[13px] tabular-nums" />
        </a>
        <a className={k.nav?.settings?.c} aria-current={k.nav?.settings?.a} href="#settings">
          <Icon name="cog" size={19} />
          <span className="flex-1">Settings</span>
          <span className="text-[13px] tabular-nums" />
        </a>
      </div>
      <div className="mt-auto flex flex-col gap-0.5">
        <div className="flex gap-2 px-0 pt-2.5 pb-1">
          <a className="so dc no-underline" href="#discord">
            <img className="w-5.25 h-4 flex-none [filter:brightness(0)_invert(1)]" src="assets/discord.png" alt="" />
            Discord
          </a>
          <a className="so gh no-underline" href="#github">
            <img className="w-4.5 h-4.5 flex-none [filter:brightness(0)_invert(1)]" src="assets/github.png" alt="" />
            GitHub
          </a>
        </div>
        <div className="mt-1.5 p-3.5 rounded-[14px] bg-s3">
          <div className="text-[14px] font-semibold">{str`Nyxara ${k.ver}`}</div>
          <div className="mt-0.75 text-[13px] leading-[1.4] text-mid" role="status">
            {k.ux}
          </div>
          <button
            className="hi w-full h-10 mt-3 px-2.5 py-0 border-0 rounded-[10px] bg-s5 text-tx text-[14px] font-medium whitespace-nowrap flex items-center justify-center gap-2"
            type="button"
            onClick={k.upd}
            disabled={k.uc}
          >
            <svg
              className={str`${k.uw} flex-none`}
              aria-hidden="true"
              width="17"
              height="17"
              viewBox="0 0 24 24"
              fill="none"
              stroke="currentColor"
              strokeWidth="2"
              strokeLinecap="round"
              strokeLinejoin="round"
            >
              <path d="M3 12a9 9 0 1 0 9-9 9.750 9.750 0 0 0-6.740 2.740L3 8" />
              <path d="M3 3v5h5" />
            </svg>
            {k.ul}
          </button>
        </div>
      </div>
    </aside>
  );
}
