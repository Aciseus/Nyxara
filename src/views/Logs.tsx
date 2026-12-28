import { Icon } from '../components/Icon';
import { WindowButtons } from '../components/WindowButtons';
import { keyOf, str } from '../lib/nx';
import type { Shown } from '../lib/page';

/* What happened. */
export function Logs({
  v: {
    again,
    busy,
    clear,
    copy,
    crash,
    events,
    files,
    filetext,
    find,
    folder,
    foot,
    k,
    line,
    lines,
    list,
    noev,
    nofiles,
    none,
    nosus,
    nx,
    onQ,
    only,
    q,
    ref,
    report,
    sus,
    tabs,
    who,
  },
}: Shown) {
  return (
    <div className="pg flex-[999_1_600px] min-w-0 min-h-0 max-h-full flex flex-col">
      <WindowButtons k={k} />
      <header className="flex flex-wrap items-center gap-2.5 px-7 pt-1 pb-4.5 flex-none">
        <h1 className="m-0 mr-3.5 text-[28px] font-semibold tracking-[-0.03em]">Logs</h1>
        <div className="flex-[1_1_400px] flex gap-0.5 overflow-x-auto [scrollbar-width:none]">
          {(tabs || []).map((t: any, i: number) => (
            <button
              key={keyOf(t, i)}
              className="ht h-9 px-3 py-0 border-0 rounded-lg text-[14px] font-medium whitespace-nowrap"
              type="button"
              aria-pressed={t.on}
              onClick={t.go}
              style={{ background: t.b, color: t.k }}
            >
              {str`${t.t} `}
              <span className="tabular-nums">{t.n}</span>
            </button>
          ))}
        </div>
        <button
          className="hb h-11 px-4 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium whitespace-nowrap flex-none"
          type="button"
          onClick={folder}
        >
          Open logs folder
        </button>
        <button
          className="hb lt h-11 px-4 py-0 border-0 rounded-[10px] bg-prim text-on text-[14px] font-medium whitespace-nowrap flex-none"
          type="button"
          onClick={report}
        >
          Make a report
        </button>
      </header>
      {list ? (
        <>
          <div className="flex flex-wrap gap-2 px-7 pt-0 pb-3 flex-none">
            <label className="flex-[0_1_184px] min-w-0 flex items-center gap-2.5 h-11 px-3.5 py-0 box-border rounded-[10px] bg-s3 text-mid">
              <Icon name="search" size={17} line={1.75} />
              <input className="in" type="text" aria-label="Search this log" placeholder="Search this log" value={q} onChange={onQ} />
            </label>
            <button className={only?.c} type="button" onClick={only?.go}>
              Problems only
            </button>
            <span className="flex-1" />
            <button
              className="hb h-11 px-4 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium whitespace-nowrap flex-none"
              type="button"
              onClick={copy}
            >
              Copy
            </button>
            <button
              className="hb h-11 px-4 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium whitespace-nowrap flex-none"
              type="button"
              onClick={clear}
            >
              Clear
            </button>
          </div>
          <main className="flex-1 min-h-0 px-7 py-0 flex">
            <div className="lgb" ref={ref} data-nt="1" tabIndex={0} aria-label="Log">
              {(lines || []).map((l: any, i: number) => (
                <div key={keyOf(l, i)} className={l.c}>
                  <time>{l.a}</time>
                  <span>{l.x}</span>
                </div>
              ))}
            </div>
            {none ? <p className="absolute self-center left-0 right-0 text-center text-mid pointer-events-none">{nx}</p> : null}
          </main>
        </>
      ) : null}
      {crash ? (
        <main className="sc flex-1 min-h-0 px-7 pt-0 pb-5">
          <div className="flex flex-col gap-4">
            <section className="rounded-[18px] bg-card px-5.5 py-5 box-border flex flex-wrap items-center gap-x-5 gap-y-3">
              <div className="flex-[1_1_320px] leading-[1.5]">
                <h2 className="mx-0 mt-0 mb-1 text-[17px] font-semibold tracking-[-0.02em]">Which mod is it?</h2>
                {busy ? <p className="m-0 text-mid">Reading the logs of the game and of Windows</p> : null}
                {sus ? (
                  <>
                    <p className="m-0 text-t2">
                      {'The last mod in the game’s log is '}
                      <b className="font-semibold text-tx" data-nt="1">
                        {who}
                      </b>
                      {' That is a hint, not proof.'}
                    </p>
                    <p className="mono mx-0 mt-1.5 mb-0 text-[13px] text-mid wrap-anywhere" data-nt="1">
                      {line}
                    </p>
                  </>
                ) : null}
                {nosus ? (
                  <p className="m-0 text-mid">
                    The logs don’t point to a mod. Nyxara can find it by switching half of your mods off at a time.
                  </p>
                ) : null}
              </div>
              <button
                className="hb h-11 px-4 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium whitespace-nowrap flex-none"
                type="button"
                onClick={again}
              >
                Read again
              </button>
              <button
                className="hb lt h-11 px-4 py-0 border-0 rounded-[10px] bg-prim text-on text-[14px] font-medium whitespace-nowrap flex-none"
                type="button"
                onClick={find}
              >
                Find the broken mod
              </button>
            </section>
            <section className="rounded-[18px] bg-card px-5.5 py-5 box-border">
              <h2 className="mx-0 mt-0 mb-2.5 text-[17px] font-semibold tracking-[-0.02em]">What Windows noted</h2>
              {(events || []).map((e: any, i: number) => (
                <p
                  key={keyOf(e, i)}
                  className="mono pick m-0 px-0 py-2.5 border-b border-b-s4 text-[13px] leading-[1.55] text-t2 whitespace-pre-wrap wrap-anywhere"
                  data-nt="1"
                >
                  {e.x}
                </p>
              ))}
              {noev ? <p className="m-0 text-mid">Windows has no crash of the game on record.</p> : null}
            </section>
            <section className="rounded-[18px] bg-card px-5.5 py-5 box-border">
              <h2 className="mx-0 mt-0 mb-2.5 text-[17px] font-semibold tracking-[-0.02em]">What the game and its loaders wrote</h2>
              <div className="flex flex-wrap gap-2 mb-3" data-nt="1">
                {(files || []).map((f: any, i: number) => (
                  <button key={keyOf(f, i)} className={f.c} type="button" onClick={f.go}>
                    {f.t}
                  </button>
                ))}
              </div>
              {nofiles ? <p className="m-0 text-mid">No log files were found in your game folder.</p> : null}
              <pre className="sheet pick">{filetext}</pre>
            </section>
          </div>
        </main>
      ) : null}
      <footer className="flex flex-wrap justify-between gap-x-4 gap-y-1 px-7 py-3 text-[13px] text-mid flex-none">
        <span>{foot}</span>
        <span>{k.build}</span>
      </footer>
    </div>
  );
}
