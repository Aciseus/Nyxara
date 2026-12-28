import { Icon } from '../components/Icon';
import { WindowButtons } from '../components/WindowButtons';
import { Cover, keyOf, str } from '../lib/nx';
import { at } from '../lib/api';
import type { Shown } from '../lib/page';

/* Mods from the mod sites. */
export function Browse({
  v: { again, away, barOut, barRef, cat, cats, clear, filt, fk, foot, found, has, k, mods, none, nx, onQ, picks, q, s, sort, sortLabel },
}: Shown) {
  return (
    <div className="pg flex-[999_1_600px] min-w-0 min-h-0 max-h-full flex flex-col">
      <WindowButtons k={k} />
      <header className="flex flex-wrap items-center gap-2.5 px-7 pt-1 pb-4.5 flex-none">
        <div className="flex-[1_1_200px]">
          <h1 className="m-0 text-[28px] font-semibold tracking-[-0.03em]">Browse</h1>
        </div>
        <label className="w-85 max-w-full flex items-center gap-2.5 h-11 px-3.5 py-0 box-border rounded-[10px] bg-s3 text-mid">
          <Icon name="search" size={17} line={1.75} />
          <input className="in" type="text" aria-label="Search mods" placeholder="Search mods" value={q} onChange={onQ} />
        </label>
        <button
          className="hb h-11 px-4.5 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
          type="button"
          onClick={sort}
        >
          {sortLabel}
        </button>
        <button
          className="hb h-11 px-4.5 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
          type="button"
          onClick={again}
        >
          Refresh
        </button>
      </header>
      <div className="fw" onMouseLeave={barOut}>
        <div className="fb" role="group" aria-label="Filter by category" ref={barRef}>
          <span className="fbg" aria-hidden="true">
            <span className="fh" data-pill="open" />
            <span className="fh fs" data-pill="cat" />
          </span>
          {(cats || []).map((c: any, i: number) => (
            <div key={keyOf(c, i)} className={c.w} data-c={c.t} onMouseEnter={c.over} onMouseLeave={c.leave}>
              <button className={c.c} type="button" aria-expanded={c.open} aria-pressed={c.on} onClick={c.go}>
                <svg className="fic" aria-hidden="true" width="18" height="18">
                  <use href={c.ic} width="100%" height="100%" />
                </svg>
                <span>{c.t}</span>
                <Icon name="cdn" size={14} line={2.2} />
              </button>
              <div className={c.m}>
                <div>
                  {(c.subs || []).map((o: any, i: number) => (
                    <button key={keyOf(o, i)} className={o.c} type="button" aria-pressed={o.on} onClick={o.go}>
                      <svg className="flex-none" aria-hidden="true" width="20" height="17">
                        <use href={o.ic} width="100%" height="100%" />
                      </svg>
                      <span className="flex-1">{o.t}</span>
                      {o.on ? <Icon name="check" size={16} line={2.4} /> : null}
                      {o.off ? <span className="pn">{o.n}</span> : null}
                    </button>
                  ))}
                  <button className="pi" type="button" onClick={c.all}>
                    {c.low}
                  </button>
                </div>
              </div>
            </div>
          ))}
        </div>
        <div className="fl">
          <span className="font-medium" role="status">
            {found}
          </span>
          {filt ? (
            <>
              <span className="flex flex-wrap items-center gap-0.5" data-fade={cat}>
                {(picks || []).map((o: any, i: number) => (
                  <button key={keyOf(o, i)} className={o.c} type="button" aria-pressed={o.on} onClick={o.go}>
                    {o.t}
                  </button>
                ))}
              </span>
              <button className="fp flex items-center gap-1.5 ml-auto" type="button" onClick={clear}>
                <Icon name="x-b" size={14} line={2.2} />
                Clear
              </button>
            </>
          ) : null}
        </div>
      </div>
      <div className="cols flex-1 min-h-0 flex flex-wrap gap-6 px-7 py-0">
        <main className="sc flex-[999_1_540px] min-w-0 px-0.75 pt-0.75 pb-5 -m-0.75">
          <div className="grid grid-cols-[repeat(auto-fill,minmax(236px,1fr))] gap-4" data-fade={fk}>
            {(mods || []).map((m: any, i: number) => (
              <article key={keyOf(m, i)} className={m.c}>
                <button className="p-0 border-0 bg-s4 h-34.5 overflow-hidden block" type="button" onClick={m.pick} aria-label={m.lbl}>
                  <Cover className="im block" aria-hidden="true" width="100%" height="138" art={m.art} />
                </button>
                <div className="flex-1 px-4 pt-3.5 pb-3 flex flex-col gap-1.25">
                  <h2 className="m-0 text-[16px] font-semibold tracking-[-0.015em]" data-nt="1">
                    {m.n}
                  </h2>
                  <p className="m-0 flex-1 text-mid leading-[1.4] text-[13px]" data-nt="1">
                    {m.d}
                  </p>
                  <div className="flex items-center justify-between mt-2">
                    <span className="flex items-center gap-1.5 text-[13px] text-t2">
                      <Icon name="down" size={15} />
                      {m.dl}
                    </span>
                    {m.i?.add ? (
                      <button
                        className="hb lt h-10 px-4 py-0 border-0 rounded-[10px] bg-prim text-on text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
                        type="button"
                        onClick={m.i?.go}
                      >
                        <Icon name="plus" size={17} />
                        Install
                      </button>
                    ) : null}
                    {m.i?.busy ? (
                      <button
                        className="border-0 text-tx relative h-10 min-w-25 px-4 py-0 rounded-[10px] overflow-hidden bg-s4 inline-flex items-center justify-center box-border"
                        type="button"
                        aria-label="Show install progress"
                        title="Show install progress"
                        onClick={m.i?.stop}
                      >
                        <span
                          className="absolute left-0 top-0 bottom-0 bg-s6 [transition:width_.25s_linear]"
                          aria-hidden="true"
                          style={{ width: m.i?.pw }}
                        />
                        <span className="mono relative text-[13px]">{m.i?.w}</span>
                      </button>
                    ) : null}
                    {m.i?.done ? (
                      <span className="h-10 px-1 py-0 inline-flex items-center justify-center gap-1.75 font-medium text-t2">
                        <Icon name="check" size={16} line={2} />
                        Installed
                      </span>
                    ) : null}
                  </div>
                </div>
              </article>
            ))}
          </div>
          {none ? (
            <>
              <p className="text-center px-5 py-15 text-mid">{nx}</p>
              <div className="flex gap-2 mt-3">
                {(away || []).map((w: any, i: number) => (
                  <button
                    key={keyOf(w, i)}
                    className="hb h-11 px-4 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border w-full -mt-2"
                    type="button"
                    onClick={w.go}
                  >
                    <Icon name="arrow-up-right" size={17} line={1.75} />
                    {w.t}
                  </button>
                ))}
              </div>
            </>
          ) : null}
        </main>
        {has ? (
          <aside className="sc flex-[1_1_312px] max-w-full box-border rounded-[20px] bg-card" data-fade={s?.n} aria-label="Mod details">
            <Cover className="block" aria-hidden="true" width="100%" height="190" art={s?.art} />
            <div className="p-5 flex flex-col gap-4">
              <div>
                <h2 className="m-0 text-[21px] font-semibold tracking-[-0.025em]" data-nt="1">
                  {s?.n}
                </h2>
                <div className="mt-1 text-mid">{str`by ${s?.a}`}</div>
              </div>
              <p className="m-0 leading-[1.55] text-t2" data-nt="1">
                {s?.d}
              </p>
              <div>
                <div className="flex justify-between gap-3 px-0 py-2.25 border-b border-b-s5">
                  <span className="text-mid">Category</span>
                  <span>{s?.k}</span>
                </div>
                <div className="flex justify-between gap-3 px-0 py-2.25 border-b border-b-s5">
                  <span className="text-mid">Type</span>
                  <span>{s?.u}</span>
                </div>
                <div className="flex justify-between gap-3 px-0 py-2.25 border-b border-b-s5">
                  <span className="text-mid">Size</span>
                  <span>{s?.z}</span>
                </div>
                <div className="flex justify-between gap-3 px-0 py-2.25 border-b border-b-s5">
                  <span className="text-mid">Downloads</span>
                  <span>{s?.dl}</span>
                </div>
                <div className="flex justify-between gap-3 px-0 py-2.25 border-b border-b-s5">
                  <span className="text-mid">Version</span>
                  <span data-nt="1">{s?.v}</span>
                </div>
                <div className="flex justify-between gap-3 px-0 py-2.25 border-b border-b-s5">
                  <span className="text-mid">Updated</span>
                  <span>{s?.w}</span>
                </div>
              </div>
              {s?.i?.add ? (
                <button
                  className="hb lt px-4 py-0 border-0 rounded-[10px] bg-prim text-on text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border w-full h-11.5"
                  type="button"
                  onClick={s?.i?.go}
                >
                  <Icon name="plus" size={17} />
                  Install
                </button>
              ) : null}
              {s?.i?.busy ? (
                <button
                  className="border-0 text-tx relative min-w-25 px-4 py-0 rounded-[10px] overflow-hidden bg-s4 inline-flex items-center justify-center box-border w-full h-11.5"
                  type="button"
                  aria-label="Show install progress"
                  title="Show install progress"
                  onClick={s?.i?.stop}
                >
                  <span
                    className="absolute left-0 top-0 bottom-0 bg-s6 [transition:width_.25s_linear]"
                    aria-hidden="true"
                    style={{ width: s?.i?.pw }}
                  />
                  <span className="mono relative text-[13px]">{s?.i?.w}</span>
                </button>
              ) : null}
              {s?.i?.done ? (
                <span className="px-1 py-0 inline-flex items-center justify-center gap-1.75 font-medium text-t2 w-full h-11.5">
                  <Icon name="check" size={16} line={2} />
                  Installed
                </span>
              ) : null}
              {s?.i?.done ? (
                <button
                  className="hb h-11 px-4 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border w-full -mt-2"
                  type="button"
                  onClick={s?.i?.rm}
                >
                  <Icon name="trash" size={17} />
                  Uninstall
                </button>
              ) : null}
              {s?.i?.up ? (
                <button
                  className="hb h-11 px-4 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border w-full -mt-2"
                  type="button"
                  onClick={s?.i?.upd}
                >
                  Update
                </button>
              ) : null}
              {(s?.sites || []).map((w: any, i: number) => (
                <button
                  key={keyOf(w, i)}
                  className="hb h-11 px-4 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border w-full -mt-2"
                  type="button"
                  onClick={w.go}
                >
                  <Icon name="arrow-up-right" size={17} line={1.75} />
                  {w.t}
                </button>
              ))}
              {s?.pics ? (
                <div className="pics one mt-1">
                  {(s?.pics || []).map((w: any, i: number) => (
                    <img key={keyOf(w, i)} className="w-full rounded-xl block" src={at(w.src)} alt="" />
                  ))}
                </div>
              ) : null}
              {(s?.more || []).map((w: any, i: number) => (
                <div key={keyOf(w, i)}>
                  <h3 className="mx-0 mt-0 mb-1 text-[14px] font-semibold">{w.t}</h3>
                  <p className="m-0 leading-[1.55] text-t2 whitespace-pre-line wrap-anywhere" data-nt="1">
                    {w.x}
                  </p>
                </div>
              ))}
            </div>
          </aside>
        ) : null}
      </div>
      <footer className="flex flex-wrap justify-between gap-x-4 gap-y-1 px-7 py-3 text-[13px] text-mid flex-none">
        <span>{foot}</span>
        <span>{k.build}</span>
      </footer>
    </div>
  );
}
