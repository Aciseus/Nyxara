import { Icon } from '../components/Icon';
import { WindowButtons } from '../components/WindowButtons';
import { Cover, keyOf, str } from '../lib/nx';
import type { Shown } from '../lib/page';

/* Your mods: the list, and the chosen one on the right. */
export function Library({
  v: {
    add,
    box,
    broken,
    canUndo,
    cat,
    cats,
    clean,
    clr,
    folder,
    foot,
    hand,
    has,
    k,
    listRef,
    make,
    none,
    onQ,
    q,
    reset,
    rows,
    s,
    sel,
    sort,
    tabs,
    undoDep,
    updAll,
    wipe,
    zero,
  },
}: Shown) {
  return (
    <div className="pg flex-[999_1_600px] min-w-0 min-h-0 max-h-full flex flex-col">
      <WindowButtons k={k} />
      <header className="flex flex-wrap items-center gap-2.5 px-7 pt-1 pb-4.5 flex-none">
        <h1 className="m-0 mr-3.5 text-[28px] font-semibold tracking-[-0.03em]">Mods</h1>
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
          className="hb h-11 px-4.5 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border min-w-38 tabular-nums"
          type="button"
          onClick={k.deploy}
        >
          {k.depText}
        </button>
        <div className="relative" data-mn="1">
          <div className="hb lt flex rounded-[10px] overflow-hidden bg-prim text-on">
            <button
              className="hi h-11 p-0 pr-4.5 pl-3.5 border-0 bg-transparent text-inherit text-[14px] font-semibold whitespace-nowrap flex items-center gap-2"
              type="button"
              onClick={k.play}
            >
              {k.idle ? <Icon name="play" size={16} /> : null}
              {k.run ? <Icon name="x" size={16} /> : null}
              {k.playText}
            </button>
            <button
              className="hi w-10 h-11 p-0 border-0 border-l border-l-t2 bg-transparent text-inherit grid place-items-center"
              type="button"
              aria-label="More ways to launch"
              aria-expanded={k.m?.launch}
              onClick={k.tg?.launch}
            >
              <Icon name="chev" size={18} />
            </button>
          </div>
          <div className={str`${k.mc?.launch} right-0 top-13 w-56`}>
            {k.idle ? (
              <button className="mi" type="button" onClick={k.plain}>
                <Icon name="play" size={17} />
                Launch without mods
              </button>
            ) : null}
            <button className="mi" type="button" onClick={k.gdir}>
              <Icon name="folder" size={17} />
              Open game folder
            </button>
          </div>
        </div>
      </header>
      <div className="cols flex-1 min-h-0 flex flex-wrap gap-6 px-7 py-0">
        <main className="flex-[999_1_560px] min-w-0 min-h-0 flex flex-col gap-2">
          <div className="flex flex-wrap gap-2 flex-none">
            <label className="flex-[1_1_200px] flex items-center gap-2.5 h-11 px-3.5 py-0 box-border rounded-[10px] bg-s3 text-mid">
              <Icon name="search" size={17} line={1.75} />
              <input
                className="in"
                data-search="1"
                type="text"
                aria-label="Search mods"
                placeholder="Search mods"
                value={q}
                onChange={onQ}
              />
              {has ? (
                <button className="tx" type="button" aria-label="Clear search" onClick={clr}>
                  <Icon name="x-b" size={15} line={2} />
                </button>
              ) : null}
            </label>
            <div className="relative" data-mn="1">
              <button
                className="hb h-11 px-4.5 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
                type="button"
                aria-expanded={k.m?.cat}
                onClick={k.tg?.cat}
              >
                {cat}
                <Icon name="chev" size={16} />
              </button>
              <div className={str`${k.mc?.cat} right-0 top-13 w-50`}>
                {(cats || []).map((c: any, i: number) => (
                  <button key={keyOf(c, i)} className="mi" type="button" onClick={c.go}>
                    <span className="flex-1">{c.t}</span>
                    {c.on ? <Icon name="check" size={16} line={2.2} /> : null}
                  </button>
                ))}
              </div>
            </div>
            <button
              className="hb h-11 px-4 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
              type="button"
              onClick={sort}
            >
              <Icon name="wand" size={17} />
              Auto-sort
            </button>
            <button
              className="hb h-11 px-4 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
              type="button"
              onClick={add}
            >
              <Icon name="plus" size={17} />
              Add mod
            </button>
            <div className="relative" data-mn="1">
              <button
                className="hi w-11 h-11 border-0 rounded-[10px] bg-s4 text-tx p-0 grid place-items-center flex-none"
                type="button"
                aria-label="More actions"
                aria-expanded={k.m?.more}
                onClick={k.tg?.more}
              >
                <Icon name="more" size={18} />
              </button>
              <div className={str`${k.mc?.more} right-0 top-13 w-55`}>
                <button className="mi" type="button" onClick={folder}>
                  <Icon name="folder" size={17} />
                  Open mods folder
                </button>
                <button className="mi" type="button" onClick={updAll}>
                  <Icon name="down" size={17} />
                  Update all mods
                </button>
                <button className="mi" type="button" onClick={make}>
                  <Icon name="plus" size={17} />
                  Make a mod
                </button>
                <button className="mi" type="button" onClick={hand}>
                  <Icon name="folder" size={17} />
                  Files added by hand
                </button>
                <button className="mi" type="button" onClick={broken}>
                  <Icon name="search" size={17} line={1.75} />
                  Find a broken mod
                </button>
                {canUndo ? (
                  <button className="mi" type="button" onClick={undoDep}>
                    <Icon name="rotate-ccw" size={17} line={1.75} />
                    Undo the last deploy
                  </button>
                ) : null}
                <button className="mi" type="button" onClick={clean}>
                  <Icon name="box" size={17} />
                  Take mods out of the game
                </button>
                <div className="h-0.25 m-1.5 bg-[#ddd]" />
                <button className="mi bad" type="button" onClick={wipe}>
                  <Icon name="trash" size={17} />
                  Remove all mods
                </button>
              </div>
            </div>
          </div>
          <div className={str`${box} flex-1 min-h-50`} ref={listRef}>
            <table className="mt">
              <thead>
                <tr>
                  <th className="w-[11%]" scope="col">
                    Order
                  </th>
                  <th className="w-[10%]" scope="col">
                    On
                  </th>
                  <th className="w-[36%]" scope="col">
                    Mod
                  </th>
                  <th className="w-[20%]" scope="col">
                    Category
                  </th>
                  <th className="w-[23%]" scope="col">
                    Status
                  </th>
                </tr>
              </thead>
              <tbody>
                {(rows || []).map((r: any, i: number) => (
                  <tr key={keyOf(r, i)} className={r.c} data-id={r.id} onClick={r.pick}>
                    <td>
                      <div className="sb flex items-center gap-0.5">
                        <button className="gr" type="button" aria-label={r.mv} onPointerDown={r.grab} onKeyDown={r.nudge}>
                          <Icon name="drag" size={18} />
                        </button>
                        <span className="tabular-nums">{r.o}</span>
                      </div>
                    </td>
                    <td>
                      <button className={r.sw} type="button" role="switch" aria-checked={r.on} aria-label={r.lab} onClick={r.turn}>
                        <span />
                      </button>
                    </td>
                    <th scope="row">
                      <div className="flex items-center gap-3">
                        <Cover className="cv2" aria-hidden="true" art={r.art} />
                        <div className="min-w-0">
                          <div className="font-medium text-[15px] overflow-hidden text-ellipsis whitespace-nowrap" data-nt="1">
                            {r.n}
                          </div>
                          <div className="sb vz text-[12px] mt-0.25">{r.vz}</div>
                        </div>
                      </div>
                    </th>
                    <td>{r.k}</td>
                    <td>
                      <span className={str`${r.sc} flex items-center gap-1.75`} style={{ fontWeight: r.fw }}>
                        {r.flag ? <Icon name="alert" size={16} /> : null}
                        {r.st}
                      </span>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
            {zero ? (
              <div className="px-5 py-19 text-center">
                <h2 className="m-0 text-[24px] font-semibold tracking-[-0.03em]">{str`No mods in ${k.p}`}</h2>
                <p className="mx-0 mt-2.5 mb-5.5 text-mid">Drag a file in here, or find something new.</p>
                <div className="flex justify-center gap-2">
                  <button
                    className="hb lt h-11 px-4 py-0 border-0 rounded-[10px] bg-prim text-on text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
                    type="button"
                    onClick={add}
                  >
                    <Icon name="plus" size={17} />
                    Add mod
                  </button>
                  <a
                    className="hb h-11 px-4.5 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
                    href="#browse"
                  >
                    Browse mods
                  </a>
                </div>
              </div>
            ) : null}
            {none ? (
              <div className="px-5 py-15 text-center text-mid">
                <p className="mx-0 mt-0 mb-3.5">No mods match.</p>
                <button
                  className="hb h-11 px-4.5 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
                  type="button"
                  onClick={reset}
                >
                  Show all mods
                </button>
              </div>
            ) : null}
          </div>
        </main>
        {sel ? (
          <section
            className="sc flex-[1_1_312px] max-w-full box-border rounded-[20px] bg-card flex flex-col"
            data-fade={s?.n}
            aria-label={s?.n}
          >
            <Cover className="block flex-none" aria-hidden="true" width="100%" height="208" art={s?.art} />
            <div className="flex-1 p-5 flex flex-col gap-4.5">
              <div>
                <h2 className="m-0 text-[21px] font-semibold tracking-[-0.025em] wrap-anywhere" data-nt="1">
                  {s?.n}
                </h2>
                <div className="mt-0.75 text-[13px] leading-[1.5] text-mid">
                  {s?.v}
                  <br />
                  {s?.when}
                </div>
                <p className="mx-0 mt-2 mb-0 leading-[1.5] text-t2" data-nt="1">
                  {s?.d}
                </p>
              </div>
              {s?.why ? <p className="m-0 px-3.5 py-3 rounded-xl bg-s3 leading-[1.5]">{s?.why}</p> : null}
              <div>
                <h3 className="mx-0 mt-0 mb-0.5 text-[13px] font-normal text-mid">What it changes</h3>
                {(s?.files || []).map((f: any, i: number) => (
                  <div key={keyOf(f, i)} className="px-0 py-2.75 border-b border-b-s5">
                    <div className="font-medium" data-nt="1">
                      {f.n}
                    </div>
                    <div className="text-[13px] mt-0.75 flex gap-1.5 items-center" style={{ color: f.k }}>
                      {f.flag ? <Icon name="alert" size={14} /> : null}
                      {f.x}
                    </div>
                  </div>
                ))}
              </div>
              {s?.clash ? (
                <a
                  className="hb lt h-11 px-4.5 py-0 border-0 rounded-[10px] bg-prim text-on text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border w-full"
                  href="#conflicts"
                >
                  Resolve conflict
                </a>
              ) : null}
              {s?.odd ? (
                <button
                  className="hb lt h-11 px-4.5 py-0 border-0 rounded-[10px] bg-prim text-on text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border w-full"
                  type="button"
                  onClick={s?.fix}
                >
                  Look for an update
                </button>
              ) : null}
              {s?.help ? (
                <button
                  className="hb lt h-11 px-4.5 py-0 border-0 rounded-[10px] bg-prim text-on text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border w-full"
                  type="button"
                  onClick={s?.helpGo}
                >
                  {s?.helpT}
                </button>
              ) : null}
              {s?.plain ? (
                <button
                  className="hb lt h-11 px-4.5 py-0 border-0 rounded-[10px] bg-prim text-on text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border w-full"
                  type="button"
                  onClick={s?.turn}
                >
                  {s?.tl}
                </button>
              ) : null}
              <div className="duo mt-auto gap-2">
                <button
                  className="hb h-11 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border px-2 py-0"
                  type="button"
                  onClick={s?.page}
                >
                  <Icon name="arrow-up-right" size={17} line={1.75} />
                  {s?.pl}
                </button>
                <button
                  className="hb h-11 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border px-2 py-0"
                  type="button"
                  onClick={s?.open}
                >
                  <Icon name="folder" size={17} />
                  Open folder
                </button>
                <button
                  className="hb h-11 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border px-2 py-0"
                  type="button"
                  onClick={s?.good}
                  aria-pressed={s?.gd}
                >
                  {s?.gl}
                </button>
                <button className="un" type="button" onClick={s?.rm}>
                  Uninstall
                </button>
                <div className="relative [grid-column:1_/_-1]" data-mn="1">
                  <button
                    className="hb h-11 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border px-2 py-0 w-full"
                    type="button"
                    onClick={k.tg?.mod}
                  >
                    More
                  </button>
                  <div className={str`${k.mc?.mod} bottom-full top-auto mb-1.5 left-0 right-0`}>
                    {(s?.acts || []).map((a: any, i: number) => (
                      <button key={keyOf(a, i)} className="mi" type="button" onClick={a.go}>
                        {a.t}
                      </button>
                    ))}
                  </div>
                </div>
              </div>
            </div>
          </section>
        ) : null}
      </div>
      <footer className="flex flex-wrap justify-between gap-x-4 gap-y-1 px-7 py-3 text-[13px] text-mid flex-none">
        <span>{foot}</span>
        <span>{k.build}</span>
      </footer>
    </div>
  );
}
