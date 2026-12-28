import { Icon } from '../components/Icon';
import { WindowButtons } from '../components/WindowButtons';
import { keyOf, str } from '../lib/nx';
import type { Shown } from '../lib/page';

/* Choosing the game, launcher and mods folders. */
export function Folders({
  v: {
    again,
    busy,
    can,
    cant,
    fl,
    foot,
    g,
    hBusy,
    hDone,
    hIdle,
    k,
    keep,
    l,
    m,
    main,
    mc,
    me,
    mk,
    mt,
    mx,
    note,
    ps,
    save,
    skip,
    to,
    v,
    where,
  },
}: Shown) {
  return (
    <div className="pg flex-[999_1_600px] min-w-0 min-h-0 max-h-full flex flex-col">
      <WindowButtons k={k} />
      <header className="flex flex-wrap items-center gap-2.5 px-7 pt-1 pb-4.5 flex-none">
        <div className="flex-[1_1_200px]">
          <h1 className="m-0 text-[28px] font-semibold tracking-[-0.03em]">Where is your game?</h1>
          <p className="mx-0 mt-1.5 mb-0 text-mid">Set this up once. You can change it later in Settings.</p>
        </div>
      </header>
      <main className="sc flex-1 min-h-0 px-7 pt-0 pb-5">
        <div className="max-w-225 flex flex-col gap-4">
          <section className={mc} aria-label="Main game folder">
            <div data-fade={mk}>
              {hIdle ? (
                <div className="hz">
                  <span className="mfi">
                    <Icon name="folder-search" size={26} line={1.6} />
                  </span>
                  <h2>{mt}</h2>
                  <p>Nyxara looks inside it and fills in everything below.</p>
                  <div>
                    <button className="hbn w" type="button" onClick={main}>
                      <Icon name="folder-plus" size={17} line={1.75} />
                      Choose main folder
                    </button>
                    <button className="hbn" type="button" onClick={again}>
                      <Icon name="search" size={17} line={1.75} />
                      Automatic Search
                    </button>
                  </div>
                </div>
              ) : null}
              {hBusy ? (
                <div className="hz" role="status">
                  <svg
                    className="ks"
                    aria-hidden="true"
                    width="44"
                    height="44"
                    viewBox="0 0 40 40"
                    fill="none"
                    strokeWidth="3.5"
                    strokeLinecap="round"
                  >
                    <circle cx="20" cy="20" r="17" stroke="var(--s5)" />
                    <path d="M20 3a17 17 0 0 1 17 17" stroke="var(--tx)" />
                  </svg>
                  <h2>{mt}</h2>
                  <p>{where}</p>
                  <div className="hzb">
                    <div style={{ transform: str`scaleX(${ps})` }} />
                  </div>
                </div>
              ) : null}
              {hDone ? (
                <>
                  <div className="hd">
                    <span className="mfi ok">
                      <Icon name="folder-check" size={24} line={1.6} />
                    </span>
                    <div>
                      <h2>{mt}</h2>
                      <p>{mx}</p>
                    </div>
                    <span>
                      <button className="hbn" type="button" onClick={main}>
                        <Icon name="folder-plus" size={17} line={1.75} />
                        Choose another
                      </button>
                      <button className="hbn" type="button" onClick={again}>
                        <Icon name="search" size={17} line={1.75} />
                        Automatic Search
                      </button>
                    </span>
                  </div>
                  {(me || []).map((r: any, i: number) => (
                    <div key={keyOf(r, i)} className="mer" role="alert">
                      <Icon name="circle-x" size={19} line={2} />
                      <span>
                        <b>{r.t}</b>
                        {r.x}
                      </span>
                    </div>
                  ))}
                </>
              ) : null}
            </div>
          </section>
          <div className={fl}>
            <section className="fr" aria-label="Game folder">
              <div className="frh">
                <span className="fri" aria-hidden="true">
                  <Icon name="puzzle" size={20} line={1.75} />
                </span>
                <div className="frt">
                  <h2>Game folder</h2>
                  {g?.set ? (
                    <p className="fp2">
                      {g?.a}
                      <b>{g?.b}</b>
                    </p>
                  ) : null}
                  {g?.un ? <p>The folder with game_scarlett_master.exe in it.</p> : null}
                </div>
                <div className="ft">
                  {(g?.tags || []).map((t: any, i: number) => (
                    <span key={keyOf(t, i)} className={t.c}>
                      {t.t}
                    </span>
                  ))}
                </div>
                {g?.many ? (
                  <button className="frb" type="button" aria-expanded={g?.open} onClick={g?.flip}>
                    Change
                    <Icon name="cdn" size={16} line={2} />
                  </button>
                ) : null}
                {g?.few ? (
                  <button className="frb" type="button" onClick={g?.other} disabled={busy}>
                    Choose
                  </button>
                ) : null}
              </div>
              {g?.warn ? (
                <p className="frw">
                  <Icon name="triangle-alert" size={16} line={2} />
                  <span>{g?.wt}</span>
                </p>
              ) : null}
              <div className={g?.fold}>
                <div>
                  <div className="fro">
                    <p>The folder with game_scarlett_master.exe in it.</p>
                    <div className="flex flex-col gap-2" role="radiogroup" aria-label="Game folder" data-fade={g?.f}>
                      {(g?.rows || []).map((r: any, i: number) => (
                        <button key={keyOf(r, i)} className={r.c} type="button" role="radio" aria-checked={r.on} onClick={r.go}>
                          <i />
                          {r.dir ? <Icon name="folder-b" size={19} line={1.75} /> : null}
                          <span className={r.pc}>
                            {r.a}
                            <b>{r.b}</b>
                          </span>
                          {r.has ? (
                            <span className="ft">
                              {(r.tags || []).map((t: any, i: number) => (
                                <span key={keyOf(t, i)} className={t.c}>
                                  {t.t}
                                </span>
                              ))}
                            </span>
                          ) : null}
                        </button>
                      ))}
                    </div>
                    <button className="frb" type="button" onClick={g?.other} disabled={busy}>
                      <Icon name="folder-plus" size={17} line={1.75} />
                      Other folder
                    </button>
                  </div>
                </div>
              </div>
            </section>
            <section className="fr" aria-label="Launcher folder">
              <div className="frh">
                <span className="fri" aria-hidden="true">
                  <Icon name="rocket" size={20} line={1.75} />
                </span>
                <div className="frt">
                  <h2>Launcher folder</h2>
                  {l?.set ? (
                    <p className="fp2">
                      {l?.a}
                      <b>{l?.b}</b>
                    </p>
                  ) : null}
                  {l?.un ? (
                    <p>
                      The folder with the program that runs the game, such as Foxhound.exe, victory.exe, darner.exe, larp.exe or vodka.exe.
                    </p>
                  ) : null}
                </div>
                <div className="ft">
                  {(l?.tags || []).map((t: any, i: number) => (
                    <span key={keyOf(t, i)} className={t.c}>
                      {t.t}
                    </span>
                  ))}
                </div>
                {l?.many ? (
                  <button className="frb" type="button" aria-expanded={l?.open} onClick={l?.flip}>
                    Change
                    <Icon name="cdn" size={16} line={2} />
                  </button>
                ) : null}
                {l?.few ? (
                  <button className="frb" type="button" onClick={l?.other} disabled={busy}>
                    Choose
                  </button>
                ) : null}
              </div>
              {l?.warn ? (
                <p className="frw">
                  <Icon name="triangle-alert" size={16} line={2} />
                  <span>{l?.wt}</span>
                </p>
              ) : null}
              <div className={l?.fold}>
                <div>
                  <div className="fro">
                    <p>
                      The folder with the program that runs the game, such as Foxhound.exe, victory.exe, darner.exe, larp.exe or vodka.exe.
                    </p>
                    <div className="flex flex-col gap-2" role="radiogroup" aria-label="Launcher folder" data-fade={l?.f}>
                      {(l?.rows || []).map((r: any, i: number) => (
                        <button key={keyOf(r, i)} className={r.c} type="button" role="radio" aria-checked={r.on} onClick={r.go}>
                          <i />
                          {r.dir ? <Icon name="folder-b" size={19} line={1.75} /> : null}
                          <span className={r.pc}>
                            {r.a}
                            <b>{r.b}</b>
                          </span>
                          {r.has ? (
                            <span className="ft">
                              {(r.tags || []).map((t: any, i: number) => (
                                <span key={keyOf(t, i)} className={t.c}>
                                  {t.t}
                                </span>
                              ))}
                            </span>
                          ) : null}
                        </button>
                      ))}
                    </div>
                    <button className="frb" type="button" onClick={l?.other} disabled={busy}>
                      <Icon name="folder-plus" size={17} line={1.75} />
                      Other folder
                    </button>
                  </div>
                </div>
              </div>
            </section>
            <section className="fr" aria-label="Mods folder">
              <div className="frh">
                <span className="fri" aria-hidden="true">
                  <Icon name="package" size={20} line={1.75} />
                </span>
                <div className="frt">
                  <h2>Mods folder</h2>
                  {m?.set ? (
                    <p className="fp2">
                      {m?.a}
                      <b>{m?.b}</b>
                    </p>
                  ) : null}
                  {m?.un ? <p>The folder with ViceHook.dll in it, or the one your launcher loads mods from.</p> : null}
                </div>
                <div className="ft">
                  {(m?.tags || []).map((t: any, i: number) => (
                    <span key={keyOf(t, i)} className={t.c}>
                      {t.t}
                    </span>
                  ))}
                </div>
                {m?.many ? (
                  <button className="frb" type="button" aria-expanded={m?.open} onClick={m?.flip}>
                    Change
                    <Icon name="cdn" size={16} line={2} />
                  </button>
                ) : null}
                {m?.few ? (
                  <button className="frb" type="button" onClick={m?.other} disabled={busy}>
                    Choose
                  </button>
                ) : null}
              </div>
              {m?.warn ? (
                <p className="frw">
                  <Icon name="triangle-alert" size={16} line={2} />
                  <span>{m?.wt}</span>
                </p>
              ) : null}
              <div className={m?.fold}>
                <div>
                  <div className="fro">
                    <p>The folder with ViceHook.dll in it, or the one your launcher loads mods from.</p>
                    <div className="flex flex-col gap-2" role="radiogroup" aria-label="Mods folder" data-fade={m?.f}>
                      {(m?.rows || []).map((r: any, i: number) => (
                        <button key={keyOf(r, i)} className={r.c} type="button" role="radio" aria-checked={r.on} onClick={r.go}>
                          <i />
                          {r.dir ? <Icon name="folder-b" size={19} line={1.75} /> : null}
                          <span className={r.pc}>
                            {r.a}
                            <b>{r.b}</b>
                          </span>
                          {r.has ? (
                            <span className="ft">
                              {(r.tags || []).map((t: any, i: number) => (
                                <span key={keyOf(t, i)} className={t.c}>
                                  {t.t}
                                </span>
                              ))}
                            </span>
                          ) : null}
                        </button>
                      ))}
                    </div>
                    <button className="frb" type="button" onClick={m?.other} disabled={busy}>
                      <Icon name="folder-plus" size={17} line={1.75} />
                      Other folder
                    </button>
                  </div>
                </div>
              </div>
            </section>
            <section className="fr" aria-label="VISE folder">
              <div className="frh">
                <span className="fri" aria-hidden="true">
                  <Icon name="package" size={20} line={1.75} />
                </span>
                <div className="frt">
                  <h2>VISE folder</h2>
                  {v?.set ? (
                    <p className="fp2">
                      {v?.a}
                      <b>{v?.b}</b>
                    </p>
                  ) : null}
                  {v?.un ? <p>Optional. The folder with vise_core.dll in it. You only need it for VISE mods.</p> : null}
                </div>
                <div className="ft">
                  {(v?.tags || []).map((t: any, i: number) => (
                    <span key={keyOf(t, i)} className={t.c}>
                      {t.t}
                    </span>
                  ))}
                </div>
                {v?.many ? (
                  <button className="frb" type="button" aria-expanded={v?.open} onClick={v?.flip}>
                    Change
                    <Icon name="cdn" size={16} line={2} />
                  </button>
                ) : null}
                {v?.few ? (
                  <button className="frb" type="button" onClick={v?.other} disabled={busy}>
                    Choose
                  </button>
                ) : null}
              </div>
              {v?.warn ? (
                <p className="frw">
                  <Icon name="triangle-alert" size={16} line={2} />
                  <span>{v?.wt}</span>
                </p>
              ) : null}
              <div className={v?.fold}>
                <div>
                  <div className="fro">
                    <p>Optional. The folder with vise_core.dll in it. You only need it for VISE mods.</p>
                    <div className="flex flex-col gap-2" role="radiogroup" aria-label="VISE folder" data-fade={v?.f}>
                      {(v?.rows || []).map((r: any, i: number) => (
                        <button key={keyOf(r, i)} className={r.c} type="button" role="radio" aria-checked={r.on} onClick={r.go}>
                          <i />
                          {r.dir ? <Icon name="folder-b" size={19} line={1.75} /> : null}
                          <span className={r.pc}>
                            {r.a}
                            <b>{r.b}</b>
                          </span>
                          {r.has ? (
                            <span className="ft">
                              {(r.tags || []).map((t: any, i: number) => (
                                <span key={keyOf(t, i)} className={t.c}>
                                  {t.t}
                                </span>
                              ))}
                            </span>
                          ) : null}
                        </button>
                      ))}
                    </div>
                    <button className="frb" type="button" onClick={v?.other} disabled={busy}>
                      <Icon name="folder-plus" size={17} line={1.75} />
                      Other folder
                    </button>
                  </div>
                </div>
              </div>
            </section>
          </div>
        </div>
      </main>
      <div className="fbar flex-none flex flex-wrap items-center gap-2.5 px-7 py-3.5 border-t border-t-s4">
        <span className="flex-[1_1_160px] text-mid text-[13px]" role="status">
          {note}
        </span>
        <a
          className="hb h-11.5 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border px-5 py-0"
          href={to}
        >
          {skip}
        </a>
        {can ? (
          <a
            className="hb lt h-11.5 border-0 rounded-[10px] bg-prim text-on text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border px-6 py-0"
            href={to}
            data-save="1"
            onClick={keep}
          >
            {save}
          </a>
        ) : null}
        {cant ? (
          <button
            className="hb lt h-11.5 border-0 rounded-[10px] bg-prim text-on text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border px-6 py-0"
            type="button"
            disabled
          >
            {save}
          </button>
        ) : null}
      </div>
      <footer className="flex flex-wrap justify-between gap-x-4 gap-y-1 px-7 py-3 text-[13px] text-mid flex-none">
        <span>{foot}</span>
        <span>{k.build}</span>
      </footer>
    </div>
  );
}
