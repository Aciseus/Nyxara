import { Fragment } from 'react';
import { Icon } from '../components/Icon';
import { Rows, TableRows } from '../components/Rows';
import { keyOf, str } from '../lib/nx';
import { Compare } from '../viewer/compare';
import { Shape, Sounds } from '../viewer/detail';
import { Model3D } from '../viewer/model';
import { Stage } from '../viewer/stage';
import { Tools } from '../viewer/tools';
import { World3D } from '../viewer/world';
import { at } from '../lib/api';
import type { Shown } from '../lib/page';

/* The RPF Manager. */
export function Rpf({
  v: {
    again,
    ak,
    back,
    crumbs,
    dd,
    err,
    ex,
    foot,
    gv,
    help,
    idx,
    is,
    k,
    known,
    li,
    lineRef,
    mi,
    mine,
    mn,
    my,
    cmp,
    noErr,
    none,
    onQ,
    openA,
    ph,
    pk,
    pv,
    q,
    read,
    root,
    rootName,
    run,
    sn,
    st,
    tabKey,
    tabsRef,
    tb,
    tree,
    up,
    w3,
  },
}: Shown) {
  return (
    <div className="flex-1 min-w-0 min-h-0 flex flex-col">
      <header className="flex items-center gap-1 h-14.5 p-0 pr-1 pl-2.5 flex-none">
        <button
          className="hi h-9.5 px-2.75 py-0 border-0 rounded-[9px] bg-transparent text-tx text-[13px] font-medium flex items-center gap-2 flex-none whitespace-nowrap"
          type="button"
          onClick={openA}
        >
          <Icon name="folder-open" size={18} line={1.75} />
          Open
        </button>
        <button
          className="hi h-9.5 border-0 rounded-[9px] bg-transparent text-tx text-[13px] font-medium flex items-center gap-2 flex-none whitespace-nowrap px-2.25 py-0"
          type="button"
          aria-label="Back"
          onClick={back}
        >
          <Icon name="arrow-left" size={18} line={1.75} />
        </button>
        <button
          className="hi h-9.5 border-0 rounded-[9px] bg-transparent text-tx text-[13px] font-medium flex items-center gap-2 flex-none whitespace-nowrap px-2.25 py-0"
          type="button"
          aria-label="Up one level"
          onClick={up}
        >
          <Icon name="arrow-up" size={18} line={1.75} />
        </button>
        <button
          className="hi h-9.5 px-2.75 py-0 border-0 rounded-[9px] bg-transparent text-tx text-[13px] font-medium flex items-center gap-2 flex-none whitespace-nowrap"
          type="button"
          onClick={read}
        >
          <Icon name="database" size={17} line={1.75} />
          {idx?.label}
        </button>
        <nav
          className="flex-[2_1_200px] min-w-0 h-10 mx-1 my-0 px-3.5 py-0 box-border rounded-[10px] bg-s3 flex items-center gap-2.25 overflow-hidden whitespace-nowrap"
          aria-label="Location"
        >
          <button className="hi border-0 bg-transparent p-0 text-[14px] text-mid" type="button" onClick={root} data-nt="1">
            {rootName}
          </button>
          {(crumbs || []).map((c: any, i: number) => (
            <Fragment key={keyOf(c, i)}>
              <span className="grid text-mid">
                <Icon name="chevron-right" size={14} line={1.75} />
              </span>
              <button className="hi border-0 bg-transparent p-0 text-[14px] font-medium" type="button" data-nt={c.nt} onClick={c.go}>
                {c.t}
              </button>
            </Fragment>
          ))}
        </nav>
        <label className="flex-[1_1_180px] min-w-30 h-10 px-3.25 py-0 box-border rounded-[10px] bg-s3 text-mid flex items-center gap-2.25">
          <Icon name="search" size={16} line={1.75} />
          <input
            className="flex-1 min-w-0 border-0 bg-transparent text-tx text-[14px] [cursor:text]"
            type="text"
            aria-label="Filter"
            placeholder={ph}
            value={q}
            onChange={onQ}
          />
        </label>
        <button
          className="hi h-9.5 border-0 rounded-[9px] bg-transparent text-tx text-[13px] font-medium flex items-center gap-2 flex-none whitespace-nowrap px-2.25 py-0"
          type="button"
          aria-label="Help"
          onClick={help}
        >
          <Icon name="circle-question-mark" size={18} line={1.75} />
        </button>
        <div className="flex flex-none">
          <button
            className="hi w-11 h-10 border-0 bg-transparent text-tx grid place-items-center p-0"
            type="button"
            aria-label="Minimise"
            onClick={k.min}
          >
            <Icon name="min" size={16} />
          </button>
          <button
            className="hi w-11 h-10 border-0 bg-transparent text-tx grid place-items-center p-0"
            type="button"
            aria-label="Maximise"
            onClick={k.max}
          >
            <Icon name="max" size={16} />
          </button>
          <button
            className="hi w-11 h-10 border-0 bg-transparent text-tx grid place-items-center p-0"
            type="button"
            aria-label="Close"
            onClick={k.quit}
          >
            <Icon name="x" size={16} />
          </button>
        </div>
      </header>
      <div className="tbs" ref={tabsRef} role="tablist" aria-label="File types" onKeyDown={tabKey}>
        <div className="tbl" ref={lineRef} aria-hidden="true" />
        <button
          className={tb?.Explorer?.c}
          type="button"
          role="tab"
          aria-selected={tb?.Explorer?.on}
          data-t="Explorer"
          onClick={tb?.Explorer?.go}
        >
          <img className="tbi" src="assets/icons/explorer.png" alt="" width="26" height="26" draggable={false} />
          Explorer
        </button>
        <span className="tbd" aria-hidden="true" />
        <button
          className={tb?.Vehicles?.c}
          type="button"
          role="tab"
          aria-selected={tb?.Vehicles?.on}
          data-t="Vehicles"
          onClick={tb?.Vehicles?.go}
        >
          <img className="tbi" src="assets/icons/vehicles.png" alt="" width="26" height="26" draggable={false} />
          Vehicles
        </button>
        <button
          className={tb?.Characters?.c}
          type="button"
          role="tab"
          aria-selected={tb?.Characters?.on}
          data-t="Characters"
          onClick={tb?.Characters?.go}
        >
          <img className="tbi" src="assets/icons/characters.png" alt="" width="26" height="26" draggable={false} />
          Characters
        </button>
        <button
          className={tb?.Clothes?.c}
          type="button"
          role="tab"
          aria-selected={tb?.Clothes?.on}
          data-t="Clothes"
          onClick={tb?.Clothes?.go}
        >
          <img className="tbi" src="assets/icons/clothes.png" alt="" width="26" height="26" draggable={false} />
          Clothes
        </button>
        <button
          className={tb?.Weapons?.c}
          type="button"
          role="tab"
          aria-selected={tb?.Weapons?.on}
          data-t="Weapons"
          onClick={tb?.Weapons?.go}
        >
          <img className="tbi" src="assets/icons/weapons.png" alt="" width="26" height="26" draggable={false} />
          Weapons
        </button>
        <span className="tbd" aria-hidden="true" />
        <button
          className={tb?.Animations?.c}
          type="button"
          role="tab"
          aria-selected={tb?.Animations?.on}
          data-t="Animations"
          onClick={tb?.Animations?.go}
        >
          <img className="tbi" src="assets/icons/animations.png" alt="" width="26" height="26" draggable={false} />
          Animations
        </button>
        <button
          className={tb?.Cutscenes?.c}
          type="button"
          role="tab"
          aria-selected={tb?.Cutscenes?.on}
          data-t="Cutscenes"
          onClick={tb?.Cutscenes?.go}
        >
          <img className="tbi" src="assets/icons/cutscenes.png" alt="" width="26" height="26" draggable={false} />
          Cutscenes
        </button>
        <button className={tb?.Audio?.c} type="button" role="tab" aria-selected={tb?.Audio?.on} data-t="Audio" onClick={tb?.Audio?.go}>
          <img className="tbi" src="assets/icons/audio.png" alt="" width="26" height="26" draggable={false} />
          Audio
        </button>
        <button className={tb?.Text?.c} type="button" role="tab" aria-selected={tb?.Text?.on} data-t="Text" onClick={tb?.Text?.go}>
          <img className="tbi" src="assets/icons/text.png" alt="" width="26" height="26" draggable={false} />
          Text
        </button>
        <button
          className={tb?.Shaders?.c}
          type="button"
          role="tab"
          aria-selected={tb?.Shaders?.on}
          data-t="Shaders"
          onClick={tb?.Shaders?.go}
        >
          <img className="tbi" src="assets/icons/shaders.png" alt="" width="26" height="26" draggable={false} />
          Shaders
        </button>
        <span className="tbd" aria-hidden="true" />
        <button className={tb?.Map?.c} type="button" role="tab" aria-selected={tb?.Map?.on} data-t="Map" onClick={tb?.Map?.go}>
          <img className="tbi" src="assets/icons/map.png" alt="" width="26" height="26" draggable={false} />
          Map
        </button>
        <button
          className={tb?.Interiors?.c}
          type="button"
          role="tab"
          aria-selected={tb?.Interiors?.on}
          data-t="Interiors"
          onClick={tb?.Interiors?.go}
        >
          <img className="tbi" src="assets/icons/interiors.png" alt="" width="26" height="26" draggable={false} />
          Interiors
        </button>
        <span className="tbd" aria-hidden="true" />
        <button className={tb?.Mining?.c} type="button" role="tab" aria-selected={tb?.Mining?.on} data-t="Mining" onClick={tb?.Mining?.go}>
          <img className="tbi" src="assets/icons/mining.png" alt="" width="26" height="26" draggable={false} />
          Mining
        </button>
        <button className={tb?.Tools?.c} type="button" role="tab" aria-selected={tb?.Tools?.on} data-t="Tools" onClick={tb?.Tools?.go}>
          <img className="tbi" src="assets/icons/tools.png" alt="" width="26" height="26" draggable={false} />
          Tools
        </button>
      </div>
      {run?.on ? (
        <div className="flex items-center gap-3.5 h-10 p-0 pr-2.5 pl-4.5 border-t border-t-s4 flex-none text-[13px] text-mid" role="status">
          <span className="min-w-0 overflow-hidden text-ellipsis whitespace-nowrap">{run?.t}</span>
          <div className={str`${run?.bar} flex-1 min-w-15 h-1.25 rounded-[3px] bg-s4 overflow-hidden`}>
            <div
              className="h-1.25 rounded-[3px] bg-[linear-gradient(90deg,_var(--a1),_var(--a2))] [transition:width_.5s_linear]"
              style={{ width: run?.w }}
            />
          </div>
          <span className="mono" data-nt="1">
            {run?.a}
          </span>
          <button className="wb" type="button" onClick={run?.stop}>
            Stop
          </button>
        </div>
      ) : null}
      <div className="body flex-1 min-h-0 flex border-t border-t-s4" data-fade={pk}>
        {is?.gate ? (
          <main className="flex-1 grid place-items-center p-6 min-h-0">
            <div className="w-full max-w-140 text-center">
              <div className="grid place-items-center text-pk mb-4.5">
                {sn?.iVehicles ? <img src="assets/icons/vehicles.png" alt="" width="88" height="88" draggable={false} /> : null}
                {sn?.iCharacters ? <img src="assets/icons/characters.png" alt="" width="88" height="88" draggable={false} /> : null}
                {sn?.iClothes ? <img src="assets/icons/clothes.png" alt="" width="88" height="88" draggable={false} /> : null}
                {sn?.iWeapons ? <img src="assets/icons/weapons.png" alt="" width="88" height="88" draggable={false} /> : null}
                {sn?.iAnimations ? <img src="assets/icons/animations.png" alt="" width="88" height="88" draggable={false} /> : null}
                {sn?.iCutscenes ? <img src="assets/icons/cutscenes.png" alt="" width="88" height="88" draggable={false} /> : null}
                {sn?.iAudio ? <img src="assets/icons/audio.png" alt="" width="88" height="88" draggable={false} /> : null}
                {sn?.iText ? <img src="assets/icons/text.png" alt="" width="88" height="88" draggable={false} /> : null}
                {sn?.iShaders ? <img src="assets/icons/shaders.png" alt="" width="88" height="88" draggable={false} /> : null}
                {sn?.iMap ? <img src="assets/icons/map.png" alt="" width="88" height="88" draggable={false} /> : null}
                {sn?.iInteriors ? <img src="assets/icons/interiors.png" alt="" width="88" height="88" draggable={false} /> : null}
                {sn?.iMining ? <img src="assets/icons/mining.png" alt="" width="88" height="88" draggable={false} /> : null}
                {sn?.iExplorer ? <img src="assets/icons/explorer.png" alt="" width="88" height="88" draggable={false} /> : null}
              </div>
              <h1 className="m-0 text-[22px] font-semibold tracking-[-0.02em]">{sn?.t}</h1>
              <p className="mx-0 mt-2.5 mb-6 text-mid leading-[1.5]">{sn?.d}</p>
              {sn?.run ? (
                <>
                  <div
                    className={str`${sn?.bar} h-2 rounded-sm bg-s4 overflow-hidden`}
                    role="progressbar"
                    aria-label="Reading"
                    aria-valuemin={0}
                    aria-valuemax={100}
                    aria-valuenow={sn?.p}
                  >
                    <div
                      className="h-2 rounded-sm bg-[linear-gradient(90deg,_var(--a1),_var(--a2))] [transition:width_.5s_linear]"
                      style={{ width: sn?.w }}
                    />
                  </div>
                  <div className="mono flex justify-between gap-4 mx-0 mt-3 mb-5.5 text-[13px] text-mid">
                    <span className="min-w-0 overflow-hidden text-ellipsis whitespace-nowrap">{sn?.f}</span>
                    <span data-nt="1">{sn?.a}</span>
                  </div>
                  <button
                    className="hb h-10 px-3.75 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 whitespace-nowrap"
                    type="button"
                    onClick={sn?.stop}
                  >
                    Stop
                  </button>
                </>
              ) : null}
              {sn?.ask ? (
                <div className="flex justify-center">
                  <button
                    className="hb lt border-0 rounded-[10px] bg-[linear-gradient(90deg,_var(--a1),_var(--a2))] text-on text-[14px] font-semibold flex items-center justify-center gap-2 flex-none h-11.5 px-5.5 py-0"
                    type="button"
                    onClick={sn?.go}
                  >
                    <Icon name="database" size={17} line={1.75} />
                    {sn?.b}
                  </button>
                </div>
              ) : null}
            </div>
          </main>
        ) : null}
        {is?.ex ? (
          <>
            <nav className="side sc w-61 flex-none box-border bg-side border-r border-r-s4 px-0 py-1.5" aria-label="Archives">
              <div>
                {(tree || []).map((r: any, i: number) => (
                  <button
                    key={keyOf(r, i)}
                    className={str`${r.c} h-9 gap-2`}
                    type="button"
                    onClick={r.go}
                    title={r.n}
                    style={{ padding: str`0 12px 0 ${r.pad}px` }}
                  >
                    {r.kids ? (
                      <span className={r.cv} onClick={r.flip}>
                        <Icon name="chevron-down" size={15} line={1.75} />
                      </span>
                    ) : null}
                    {r.fo ? (
                      <span className="grid text-fo">
                        <img className="flex-none" src="assets/icons/folder.png" alt="" width="20" height="20" draggable={false} />
                      </span>
                    ) : null}
                    {r.rp ? (
                      <span className="grid text-pk">
                        <img className="flex-none" src="assets/icons/archive.png" alt="" width="20" height="20" draggable={false} />
                      </span>
                    ) : null}
                    <span className="min-w-0 overflow-hidden text-ellipsis whitespace-nowrap" data-nt="1">
                      {r.n}
                    </span>
                  </button>
                ))}
                <div className="h-0.25 bg-s4 mx-3.5 my-2" />
                <button className={str`${mine?.c} h-9.5 p-0 pr-3 pl-4 gap-2.25 font-medium`} type="button" onClick={mine?.go}>
                  <span className="grid text-pk">
                    <Icon name="pencil" size={18} line={1.75} />
                  </span>
                  Your mod<span className="mono text-mid">{mine?.n}</span>
                </button>
              </div>
            </nav>
            <main className="flex-1 min-w-0 min-h-0 flex flex-col" data-fade={ak}>
              {ex?.has ? (
                <>
                  <div
                    className="flex items-center h-10 p-0 pr-6.5 pl-12 border-b border-b-s4 text-[13px] text-mid flex-none"
                    aria-hidden="true"
                  >
                    <span className="flex-1">Name</span>
                    <span className="w-42.5">Type</span>
                    <span className="w-27.5 text-right">Size</span>
                    <span className="w-32.5 text-right">Offset</span>
                  </div>
                  {ex?.wait ? (
                    <div className="flex-1 flex items-center justify-center gap-3 text-mid">
                      <svg
                        className="sp"
                        aria-hidden="true"
                        width="18"
                        height="18"
                        viewBox="0 0 18 18"
                        fill="none"
                        stroke="var(--pk)"
                        strokeWidth="2"
                        strokeLinecap="round"
                      >
                        <path d="M9 2a7 7 0 1 1-6.500 4.500" />
                      </svg>
                      <span>{str`Opening ${ex?.name}`}</span>
                    </div>
                  ) : null}
                  {ex?.list ? (
                    <div key={ex?.at} className="sc flex-1 min-h-0 px-0 pt-2 pb-5">
                      <div>
                        {(ex?.groups || []).map((g: any, i: number) => (
                          <section key={keyOf(g, i)} className="pt-1.5">
                            <h2 className="m-0">
                              <button
                                className="rw h-9 px-5 py-0 gap-2.25 text-[13px] font-semibold text-pk"
                                type="button"
                                aria-expanded={g.open}
                                onClick={g.flip}
                              >
                                <span className={str`${g.cv} text-mid`}>
                                  <Icon name="chevron-down" size={15} line={1.75} />
                                </span>
                                {g.t}
                                <span className="mono text-mid font-normal">{g.n}</span>
                                <span className="flex-1 h-0.25 bg-s4 ml-1" />
                              </button>
                            </h2>
                            <div className={g.fold}>
                              <div>
                                <Rows
                                  count={g.open ? g.rows.length : 0}
                                  height={36}
                                  more={g.more ? g.all : null}
                                  draw={(at) => {
                                    const f = g.make(g.rows[at]);
                                    return (
                                      <button
                                        key={f.key}
                                        className={str`${f.c} h-9 p-0 pr-6.5 pl-5.5 gap-2.5`}
                                        type="button"
                                        onClick={f.go}
                                      >
                                        {f.fo ? (
                                          <span className="grid text-fo">
                                            <img
                                              className="flex-none"
                                              src="assets/icons/folder.png"
                                              alt=""
                                              width="20"
                                              height="20"
                                              draggable={false}
                                            />
                                          </span>
                                        ) : null}
                                        {f.rp ? (
                                          <span className="grid text-pk">
                                            <img
                                              className="flex-none"
                                              src="assets/icons/archive.png"
                                              alt=""
                                              width="20"
                                              height="20"
                                              draggable={false}
                                            />
                                          </span>
                                        ) : null}
                                        {f.bi ? (
                                          <span className="grid text-mid">
                                            <img
                                              className="flex-none"
                                              src="assets/icons/data.png"
                                              alt=""
                                              width="20"
                                              height="20"
                                              draggable={false}
                                            />
                                          </span>
                                        ) : null}
                                        {f.tx ? (
                                          <span className="grid text-t2">
                                            <img
                                              className="flex-none"
                                              src="assets/icons/texture.png"
                                              alt=""
                                              width="20"
                                              height="20"
                                              draggable={false}
                                            />
                                          </span>
                                        ) : null}
                                        {f.fi ? (
                                          <span className="grid text-mid">
                                            <img
                                              className="flex-none"
                                              src="assets/icons/file.png"
                                              alt=""
                                              width="20"
                                              height="20"
                                              draggable={false}
                                            />
                                          </span>
                                        ) : null}
                                        <span className="flex-1 min-w-0 overflow-hidden text-ellipsis whitespace-nowrap" data-nt="1">
                                          {f.n}
                                        </span>
                                        <span className="w-42.5 text-mid text-[13px]">{f.t}</span>
                                        <span className="mono w-27.5 text-right text-[13px] text-t2">{f.s}</span>
                                        <span className="mono w-30 text-right text-[13px] text-mid">{f.o}</span>
                                      </button>
                                    );
                                  }}
                                />
                              </div>
                            </div>
                          </section>
                        ))}
                        {ex?.none ? <p className="mx-5 my-12 text-center text-mid">{ex?.nt}</p> : null}
                      </div>
                    </div>
                  ) : null}
                </>
              ) : null}
            </main>
            <aside className="side sc w-85 flex-none box-border bg-side border-l border-l-s4" aria-label="File">
              {pv?.on ? (
                <div>
                  <div className="flex items-center gap-3 px-4.5 py-3.5">
                    <div className="flex-1 min-w-0">
                      <h2 className="mono m-0 text-[15px] font-medium wrap-anywhere" data-nt="1">
                        {pv?.n}
                      </h2>
                      <div className="text-[13px] text-mid mt-1">{pv?.t}</div>
                    </div>
                    <button
                      className="hb lt h-10 px-3.75 py-0 border-0 rounded-[10px] bg-[linear-gradient(90deg,_var(--a1),_var(--a2))] text-on text-[14px] font-semibold flex items-center justify-center gap-2 flex-none"
                      type="button"
                      onClick={pv?.open}
                    >
                      <Icon name="maximize-2" size={15} line={2} />
                      Open
                    </button>
                  </div>
                  <div className="flex gap-0.5 px-3.5 pt-0 pb-2.5" role="tablist">
                    {(pv?.tabs || []).map((t: any, i: number) => (
                      <button
                        key={keyOf(t, i)}
                        className="ht h-8 px-2.5 py-0 border-0 rounded-lg text-[13px] font-medium"
                        type="button"
                        aria-pressed={t.on}
                        onClick={t.go}
                        style={{ background: t.b, color: t.k }}
                      >
                        {t.t}
                      </button>
                    ))}
                  </div>
                  <div className="mx-4.5 my-0 h-70 rounded-xl bg-bg overflow-hidden">
                    {pv?.wait ? (
                      <div className="h-full flex items-center justify-center gap-3 text-mid">
                        <svg
                          className="sp"
                          aria-hidden="true"
                          width="18"
                          height="18"
                          viewBox="0 0 18 18"
                          fill="none"
                          stroke="var(--pk)"
                          strokeWidth="2"
                          strokeLinecap="round"
                        >
                          <path d="M9 2a7 7 0 1 1-6.500 4.500" />
                        </svg>
                        <span>{pv?.wt}</span>
                      </div>
                    ) : null}
                    {pv?.model ? <Model3D src={pv?.src} off={pv?.off} parts={pv?.parts} quality={pv?.q} /> : null}
                    {pv?.pic ? (
                      <div className="sc h-full">
                        <div className={str`${pv?.pc} p-3 box-border`}>
                          {(pv?.pics || []).map((w: any, i: number) => (
                            <figure key={keyOf(w, i)}>
                              <img src={at(w.src)} alt="" />
                              <figcaption data-nt="1">{w.n}</figcaption>
                            </figure>
                          ))}
                        </div>
                      </div>
                    ) : null}
                    {pv?.bank ? <Sounds path={pv?.path} /> : null}
                    {pv?.snd ? (
                      <div className="p-4.5 grid gap-3">
                        {(pv?.pics || []).map((w: any, i: number) => (
                          <div key={keyOf(w, i)}>
                            <div className="text-[13px] text-mid mb-1.5" data-nt="1">
                              {w.n}
                            </div>
                            <audio controls src={at(w.src)} controlsList="nodownload" />
                          </div>
                        ))}
                      </div>
                    ) : null}
                    {pv?.txt ? (
                      <div className="sc h-full">
                        <pre className="sheet px-4 py-3.5">{pv?.text}</pre>
                      </div>
                    ) : null}
                    {pv?.hex ? (
                      <div className="h-full overflow-auto px-3.5 py-3 box-border">
                        <table className="hexa">
                          <tbody>
                            {(pv?.rows || []).map((r: any, i: number) => (
                              <tr key={keyOf(r, i)}>
                                <td data-nt="1">{r.a}</td>
                                <td data-nt="1">{r.b}</td>
                                <td data-nt="1">{r.c}</td>
                              </tr>
                            ))}
                          </tbody>
                        </table>
                        {pv?.mb ? (
                          <div className="flex gap-2 mt-3">
                            <button
                              className="hb px-3.75 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 whitespace-nowrap h-9"
                              type="button"
                              onClick={pv?.prev}
                            >
                              Earlier
                            </button>
                            <button
                              className="hb px-3.75 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 whitespace-nowrap h-9"
                              type="button"
                              onClick={pv?.next}
                            >
                              Further
                            </button>
                          </div>
                        ) : null}
                      </div>
                    ) : null}
                    {pv?.msg ? (
                      <div className="h-full grid place-items-center p-4.5 box-border text-center text-mid leading-[1.5]">
                        <span>{pv?.mt}</span>
                      </div>
                    ) : null}
                    {pv?.rel ? (
                      <div className="sc h-full p-2 box-border">
                        {(pv?.like || []).map((r: any, i: number) => (
                          <button key={keyOf(r, i)} className="rw h-9.5 px-2.5 py-0 rounded-lg gap-2.5" type="button" onClick={r.go}>
                            <span className="flex-1 min-w-0 overflow-hidden text-ellipsis whitespace-nowrap" data-nt="1">
                              {r.n}
                            </span>
                            <span className="text-[13px] text-mid">{r.t}</span>
                          </button>
                        ))}
                      </div>
                    ) : null}
                  </div>
                  <dl className="mx-4.5 mt-3.5 mb-2">
                    {(pv?.facts || []).map((r: any, i: number) => (
                      <div key={keyOf(r, i)} className="flex px-0 py-1.5 text-[14px]">
                        <dt className="w-26 flex-none text-mid">{r.n}</dt>
                        <dd className="m-0 min-w-0 wrap-anywhere">{r.w}</dd>
                      </div>
                    ))}
                  </dl>
                  <div className="duo gap-2 px-4.5 pt-1.5 pb-5">
                    {pv?.ed ? (
                      <>
                        <button
                          className="hb h-10 px-3.75 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 whitespace-nowrap"
                          type="button"
                          onClick={pv?.edit}
                        >
                          <Icon name="pencil" size={18} line={1.75} />
                          Edit a copy
                        </button>
                        <button
                          className="hb h-10 px-3.75 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 whitespace-nowrap"
                          type="button"
                          onClick={pv?.repl}
                        >
                          Replace
                        </button>
                      </>
                    ) : null}
                    <button
                      className="hb h-10 px-3.75 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 whitespace-nowrap"
                      type="button"
                      onClick={pv?.save}
                    >
                      <Icon name="down" size={17} />
                      Save a copy
                    </button>
                    <button
                      className="hb h-10 px-3.75 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 whitespace-nowrap"
                      type="button"
                      onClick={pv?.orig}
                    >
                      Save raw
                    </button>
                    {pv?.map ? (
                      <button
                        className="hb h-10 px-3.75 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 whitespace-nowrap [grid-column:1_/_-1]"
                        type="button"
                        onClick={pv?.onMap}
                      >
                        Show on the map
                      </button>
                    ) : null}
                    {pv?.far ? (
                      <button
                        className="hb h-10 px-3.75 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 whitespace-nowrap [grid-column:1_/_-1]"
                        type="button"
                        onClick={pv?.show}
                      >
                        Show in Explorer
                      </button>
                    ) : null}
                  </div>
                </div>
              ) : null}
              {pv?.no ? (
                <div className="px-5 py-5.5 text-mid leading-[1.6]">
                  <h2 className="mx-0 mt-0 mb-1.5 text-[15px] font-semibold text-tx">{pv?.ht}</h2>
                  <p className="m-0">{pv?.hx}</p>
                </div>
              ) : null}
            </aside>
          </>
        ) : null}
        {is?.mine ? (
          <>
            <nav className="side sc w-61 flex-none box-border bg-side border-r border-r-s4 px-0 py-1.5" aria-label="Archives">
              <div>
                {(tree || []).map((r: any, i: number) => (
                  <button
                    key={keyOf(r, i)}
                    className={str`${r.c} h-9 gap-2`}
                    type="button"
                    onClick={r.go}
                    title={r.n}
                    style={{ padding: str`0 12px 0 ${r.pad}px` }}
                  >
                    {r.kids ? (
                      <span className={r.cv} onClick={r.flip}>
                        <Icon name="chevron-down" size={15} line={1.75} />
                      </span>
                    ) : null}
                    {r.fo ? (
                      <span className="grid text-fo">
                        <img className="flex-none" src="assets/icons/folder.png" alt="" width="20" height="20" draggable={false} />
                      </span>
                    ) : null}
                    {r.rp ? (
                      <span className="grid text-pk">
                        <img className="flex-none" src="assets/icons/archive.png" alt="" width="20" height="20" draggable={false} />
                      </span>
                    ) : null}
                    <span className="min-w-0 overflow-hidden text-ellipsis whitespace-nowrap" data-nt="1">
                      {r.n}
                    </span>
                  </button>
                ))}
                <div className="h-0.25 bg-s4 mx-3.5 my-2" />
                <button className={str`${mine?.c} h-9.5 p-0 pr-3 pl-4 gap-2.25 font-medium`} type="button" onClick={mine?.go}>
                  <span className="grid text-pk">
                    <Icon name="pencil" size={18} line={1.75} />
                  </span>
                  Your mod<span className="mono text-mid">{mine?.n}</span>
                </button>
              </div>
            </nav>
            <main className="sc flex-1 min-w-0 min-h-0 p-5">
              <div className="flex flex-col gap-3.5 max-w-225">
                <section className="rounded-[14px] bg-card px-5 py-4.5 box-border">
                  <div className="flex flex-wrap items-center gap-2.5">
                    <div className="flex-[1_1_260px]">
                      <h1 className="m-0 text-[17px] font-semibold">Your mod</h1>
                      <p className="mx-0 mt-1.25 mb-0 text-mid leading-[1.5]">
                        Files you edit or replace are kept here. The game’s archives stay as they are.
                      </p>
                    </div>
                    {my?.any ? (
                      <>
                        <button
                          className="hb h-10 px-3.75 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 whitespace-nowrap"
                          type="button"
                          onClick={my?.wipe}
                        >
                          Throw all away
                        </button>
                        <button
                          className="hb lt h-10 px-3.75 py-0 border-0 rounded-[10px] bg-[linear-gradient(90deg,_var(--a1),_var(--a2))] text-on text-[14px] font-semibold flex items-center justify-center gap-2 flex-none"
                          type="button"
                          onClick={my?.put}
                        >
                          Install
                        </button>
                      </>
                    ) : null}
                  </div>
                  {(my?.rows || []).map((r: any, i: number) => (
                    <div key={keyOf(r, i)} className="flex flex-wrap items-center gap-x-3 gap-y-2 px-0 py-3 border-t border-t-s4 mt-3">
                      <div className="flex-[1_1_260px] min-w-0">
                        <div className="mono text-[13px] wrap-anywhere" data-nt="1">
                          {r.n}
                        </div>
                        <div className="text-[13px] text-mid mt-0.75">{r.x}</div>
                      </div>
                      <button
                        className="hb h-10 px-3.75 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 whitespace-nowrap"
                        type="button"
                        onClick={r.both}
                        disabled={r.same}
                      >
                        Compare
                      </button>
                      <button
                        className="hb h-10 px-3.75 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 whitespace-nowrap"
                        type="button"
                        onClick={r.open}
                      >
                        Open
                      </button>
                      <button
                        className="hb h-10 px-3.75 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 whitespace-nowrap"
                        type="button"
                        onClick={r.drop}
                      >
                        Take out
                      </button>
                    </div>
                  ))}
                  {my?.zero ? (
                    <p className="mx-0 mt-4 mb-0 text-mid">Nothing here yet. Choose a file in the list, then Edit a copy or Replace.</p>
                  ) : null}
                </section>
                <section className="rounded-[14px] bg-card px-5 py-4.5 box-border">
                  <h2 className="m-0 text-[17px] font-semibold">Installed archive mods</h2>
                  {(my?.mods || []).map((r: any, i: number) => (
                    <div key={keyOf(r, i)} className="flex items-center gap-3 px-0 py-3 border-b border-b-s4">
                      <div className="flex-1 min-w-0">
                        <span data-nt="1">{r.n}</span>
                        <span className="mono ml-2.5 text-[13px] text-mid" data-nt="1">
                          {r.v}
                        </span>
                      </div>
                      <button
                        className="hb h-10 px-3.75 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 whitespace-nowrap"
                        type="button"
                        onClick={r.rm}
                      >
                        Uninstall
                      </button>
                    </div>
                  ))}
                  {my?.nomods ? (
                    <p className="mx-0 mt-3 mb-0 text-mid">
                      None yet. A mod that changes files inside archives appears here after you install it.
                    </p>
                  ) : null}
                </section>
              </div>
            </main>
          </>
        ) : null}
        {is?.cmp ? <Compare place={cmp?.place} quality={cmp?.quality} close={cmp?.close} /> : null}
        {is?.world ? <World3D to={w3?.to} quality={w3?.q} show={w3?.show} flat={w3?.flat} /> : null}
        {is?.stage ? <Stage kind={st?.kind} q={st?.q} game={st?.game} quality={st?.quality} show={st?.show} files={st?.files} /> : null}
        {is?.tools ? <Tools quality={is?.tl?.quality} show={is?.tl?.show} /> : null}
        {is?.li ? (
          <>
            <main className="flex-1 min-w-0 min-h-0 flex flex-col">
              <div className="flex items-center gap-3 min-h-12 px-5 py-0 box-border border-b border-b-s4 flex-none">
                <h1 className="m-0 text-[15px] font-semibold">{li?.t}</h1>
                <span className="mono text-mid">{li?.n}</span>
                <span className="flex-1" />
                {is?.tomap ? (
                  <button className="wb" type="button" onClick={w3?.deep}>
                    Show the map
                  </button>
                ) : null}
                {is?.tost ? (
                  <button className="wb" type="button" onClick={st?.shapes}>
                    Show in 3D
                  </button>
                ) : null}
                <div className="relative" data-dd="1" data-mn="1">
                  <button
                    className="hi h-9 p-0 pr-2.5 pl-3.5 border-0 rounded-[9px] bg-s4 text-tx text-[13px] font-medium flex items-center gap-2"
                    type="button"
                    aria-expanded={dd?.on}
                    onClick={dd?.flip}
                  >
                    {dd?.label}
                    <Icon name="chev-b" size={16} line={1.75} />
                  </button>
                  <div className={dd?.c}>
                    {(dd?.items || []).map((c: any, i: number) => (
                      <button key={keyOf(c, i)} className="rw h-9 px-2.5 py-0 rounded-lg" type="button" onClick={c.go}>
                        <span className="flex-1">{c.t}</span>
                        {c.on ? <Icon name="check" size={15} line={2} /> : null}
                      </button>
                    ))}
                  </div>
                </div>
                <button
                  className="hi h-9.5 px-2.75 py-0 border-0 rounded-[9px] bg-transparent text-tx text-[13px] font-medium flex items-center gap-2 flex-none whitespace-nowrap"
                  type="button"
                  onClick={li?.csv}
                >
                  <Icon name="file-down" size={16} line={1.75} />
                  CSV
                </button>
              </div>
              <div key={li?.at} className="sc flex-1 min-h-0">
                <div>
                  <table className="d min-w-140">
                    <thead>
                      <tr>
                        {(li?.heads || []).map((h: any, i: number) => (
                          <th key={keyOf(h, i)} className={h.c} scope="col" style={{ width: h.w }}>
                            {h.t}
                          </th>
                        ))}
                      </tr>
                    </thead>
                    <TableRows
                      count={(li?.rows || []).length}
                      height={36}
                      columns={(li?.heads || []).length || 1}
                      more={li?.more ? li.all : null}
                      draw={(at) => {
                        const r = li.make(li.rows[at]);
                        return (
                          <tr key={r.key} className={r.c} onClick={r.go}>
                            <th scope="row">
                              <button type="button" data-nt="1">
                                {r.n}
                              </button>
                            </th>
                            {(r.cells || []).map((q: any, i: number) => (
                              <td key={keyOf(q, i)} className={str`${q.c} text-[13px]`} data-nt={q.nt}>
                                {q.t}
                              </td>
                            ))}
                          </tr>
                        );
                      }}
                    />
                  </table>
                  {none ? <p className="mx-5 my-12 text-center text-mid">{none}</p> : null}
                </div>
              </div>
            </main>
            {is?.side ? (
              <aside className="side sc w-85 flex-none box-border bg-side border-l border-l-s4" aria-label="File">
                {pv?.on ? (
                  <div>
                    <div className="flex items-center gap-3 px-4.5 py-3.5">
                      <div className="flex-1 min-w-0">
                        <h2 className="mono m-0 text-[15px] font-medium wrap-anywhere" data-nt="1">
                          {pv?.n}
                        </h2>
                        <div className="text-[13px] text-mid mt-1">{pv?.t}</div>
                      </div>
                      <button
                        className="hb lt h-10 px-3.75 py-0 border-0 rounded-[10px] bg-[linear-gradient(90deg,_var(--a1),_var(--a2))] text-on text-[14px] font-semibold flex items-center justify-center gap-2 flex-none"
                        type="button"
                        onClick={pv?.open}
                      >
                        <Icon name="maximize-2" size={15} line={2} />
                        Open
                      </button>
                    </div>
                    <div className="flex gap-0.5 px-3.5 pt-0 pb-2.5" role="tablist">
                      {(pv?.tabs || []).map((t: any, i: number) => (
                        <button
                          key={keyOf(t, i)}
                          className="ht h-8 px-2.5 py-0 border-0 rounded-lg text-[13px] font-medium"
                          type="button"
                          aria-pressed={t.on}
                          onClick={t.go}
                          style={{ background: t.b, color: t.k }}
                        >
                          {t.t}
                        </button>
                      ))}
                    </div>
                    <div className="mx-4.5 my-0 h-70 rounded-xl bg-bg overflow-hidden">
                      {pv?.wait ? (
                        <div className="h-full flex items-center justify-center gap-3 text-mid">
                          <svg
                            className="sp"
                            aria-hidden="true"
                            width="18"
                            height="18"
                            viewBox="0 0 18 18"
                            fill="none"
                            stroke="var(--pk)"
                            strokeWidth="2"
                            strokeLinecap="round"
                          >
                            <path d="M9 2a7 7 0 1 1-6.500 4.500" />
                          </svg>
                          <span>{pv?.wt}</span>
                        </div>
                      ) : null}
                      {pv?.model ? <Model3D src={pv?.src} off={pv?.off} parts={pv?.parts} quality={pv?.q} /> : null}
                      {pv?.pic ? (
                        <div className="sc h-full">
                          <div className={str`${pv?.pc} p-3 box-border`}>
                            {(pv?.pics || []).map((w: any, i: number) => (
                              <figure key={keyOf(w, i)}>
                                <img src={at(w.src)} alt="" />
                                <figcaption data-nt="1">{w.n}</figcaption>
                              </figure>
                            ))}
                          </div>
                        </div>
                      ) : null}
                      {pv?.bank ? <Sounds path={pv?.path} /> : null}
                      {pv?.snd ? (
                        <div className="p-4.5 grid gap-3">
                          {(pv?.pics || []).map((w: any, i: number) => (
                            <div key={keyOf(w, i)}>
                              <div className="text-[13px] text-mid mb-1.5" data-nt="1">
                                {w.n}
                              </div>
                              <audio controls src={at(w.src)} controlsList="nodownload" />
                            </div>
                          ))}
                        </div>
                      ) : null}
                      {pv?.txt ? (
                        <div className="sc h-full">
                          <pre className="sheet px-4 py-3.5">{pv?.text}</pre>
                        </div>
                      ) : null}
                      {pv?.hex ? (
                        <div className="h-full overflow-auto px-3.5 py-3 box-border">
                          <table className="hexa">
                            <tbody>
                              {(pv?.rows || []).map((r: any, i: number) => (
                                <tr key={keyOf(r, i)}>
                                  <td data-nt="1">{r.a}</td>
                                  <td data-nt="1">{r.b}</td>
                                  <td data-nt="1">{r.c}</td>
                                </tr>
                              ))}
                            </tbody>
                          </table>
                          {pv?.mb ? (
                            <div className="flex gap-2 mt-3">
                              <button
                                className="hb px-3.75 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 whitespace-nowrap h-9"
                                type="button"
                                onClick={pv?.prev}
                              >
                                Earlier
                              </button>
                              <button
                                className="hb px-3.75 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 whitespace-nowrap h-9"
                                type="button"
                                onClick={pv?.next}
                              >
                                Further
                              </button>
                            </div>
                          ) : null}
                        </div>
                      ) : null}
                      {pv?.msg ? (
                        <div className="h-full grid place-items-center p-4.5 box-border text-center text-mid leading-[1.5]">
                          <span>{pv?.mt}</span>
                        </div>
                      ) : null}
                      {pv?.rel ? (
                        <div className="sc h-full p-2 box-border">
                          {(pv?.like || []).map((r: any, i: number) => (
                            <button key={keyOf(r, i)} className="rw h-9.5 px-2.5 py-0 rounded-lg gap-2.5" type="button" onClick={r.go}>
                              <span className="flex-1 min-w-0 overflow-hidden text-ellipsis whitespace-nowrap" data-nt="1">
                                {r.n}
                              </span>
                              <span className="text-[13px] text-mid">{r.t}</span>
                            </button>
                          ))}
                        </div>
                      ) : null}
                    </div>
                    <dl className="mx-4.5 mt-3.5 mb-2">
                      {(pv?.facts || []).map((r: any, i: number) => (
                        <div key={keyOf(r, i)} className="flex px-0 py-1.5 text-[14px]">
                          <dt className="w-26 flex-none text-mid">{r.n}</dt>
                          <dd className="m-0 min-w-0 wrap-anywhere">{r.w}</dd>
                        </div>
                      ))}
                    </dl>
                    <div className="duo gap-2 px-4.5 pt-1.5 pb-5">
                      {pv?.ed ? (
                        <>
                          <button
                            className="hb h-10 px-3.75 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 whitespace-nowrap"
                            type="button"
                            onClick={pv?.edit}
                          >
                            <Icon name="pencil" size={18} line={1.75} />
                            Edit a copy
                          </button>
                          <button
                            className="hb h-10 px-3.75 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 whitespace-nowrap"
                            type="button"
                            onClick={pv?.repl}
                          >
                            Replace
                          </button>
                        </>
                      ) : null}
                      <button
                        className="hb h-10 px-3.75 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 whitespace-nowrap"
                        type="button"
                        onClick={pv?.save}
                      >
                        <Icon name="down" size={17} />
                        Save a copy
                      </button>
                      <button
                        className="hb h-10 px-3.75 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 whitespace-nowrap"
                        type="button"
                        onClick={pv?.orig}
                      >
                        Save raw
                      </button>
                      {pv?.map ? (
                        <button
                          className="hb h-10 px-3.75 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 whitespace-nowrap [grid-column:1_/_-1]"
                          type="button"
                          onClick={pv?.onMap}
                        >
                          Show on the map
                        </button>
                      ) : null}
                      {pv?.far ? (
                        <button
                          className="hb h-10 px-3.75 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 whitespace-nowrap [grid-column:1_/_-1]"
                          type="button"
                          onClick={pv?.show}
                        >
                          Show in Explorer
                        </button>
                      ) : null}
                    </div>
                  </div>
                ) : null}
                {pv?.no ? (
                  <div className="px-5 py-5.5 text-mid leading-[1.6]">
                    <h2 className="mx-0 mt-0 mb-1.5 text-[15px] font-semibold text-tx">{pv?.ht}</h2>
                    <p className="m-0">{pv?.hx}</p>
                  </div>
                ) : null}
              </aside>
            ) : null}
          </>
        ) : null}
        {is?.wide ? (
          <>
            <main className="flex-1 min-w-0 min-h-0 flex flex-col">
              <div className="flex items-center gap-3 min-h-12 px-5 py-0 box-border border-b border-b-s4 flex-none">
                <h1 className="mono m-0 text-[15px] font-medium min-w-0 overflow-hidden text-ellipsis whitespace-nowrap" data-nt="1">
                  {pv?.n}
                </h1>
                <span className="flex-1" />
                <div className="flex gap-0.5 p-0" role="tablist">
                  {(pv?.tabs || []).map((t: any, i: number) => (
                    <button
                      key={keyOf(t, i)}
                      className="ht h-8 px-2.5 py-0 border-0 rounded-lg text-[13px] font-medium"
                      type="button"
                      aria-pressed={t.on}
                      onClick={t.go}
                      style={{ background: t.b, color: t.k }}
                    >
                      {t.t}
                    </button>
                  ))}
                </div>
                <button
                  className="hi h-9.5 px-2.75 py-0 border-0 rounded-[9px] bg-transparent text-tx text-[13px] font-medium flex items-center gap-2 flex-none whitespace-nowrap"
                  type="button"
                  onClick={pv?.close}
                >
                  <Icon name="arrow-left" size={18} line={1.75} />
                  Back to the list
                </button>
              </div>
              {pv?.shape ? (
                <Shape
                  path={pv?.path}
                  name={pv?.n}
                  src={pv?.src}
                  wait={pv?.wt}
                  off={pv?.off}
                  parts={pv?.parts}
                  quality={pv?.q}
                  list={pv?.pl}
                  all={pv?.all}
                  fit={pv?.fit}
                  facts={pv?.facts}
                  ed={pv?.ed}
                  edit={pv?.edit}
                  repl={pv?.repl}
                  save={pv?.save}
                  orig={pv?.orig}
                  show={pv?.show}
                />
              ) : null}
              {pv?.plain ? (
                <div className="flex-1 min-h-0 [background-image:radial-gradient(var(--s5)_1px,_transparent_1.4px)] [background-size:24px_24px]">
                  {pv?.wait ? (
                    <div className="h-full flex items-center justify-center gap-3 text-mid">
                      <svg
                        className="sp"
                        aria-hidden="true"
                        width="18"
                        height="18"
                        viewBox="0 0 18 18"
                        fill="none"
                        stroke="var(--pk)"
                        strokeWidth="2"
                        strokeLinecap="round"
                      >
                        <path d="M9 2a7 7 0 1 1-6.500 4.500" />
                      </svg>
                      <span>{pv?.wt}</span>
                    </div>
                  ) : null}
                  {pv?.model ? <Model3D src={pv?.src} off={pv?.off} parts={pv?.parts} quality={pv?.q} /> : null}
                  {pv?.pic ? (
                    <div className="sc h-full">
                      <div className={str`${pv?.pc} p-3 box-border`}>
                        {(pv?.pics || []).map((w: any, i: number) => (
                          <figure key={keyOf(w, i)}>
                            <img src={at(w.src)} alt="" />
                            <figcaption data-nt="1">{w.n}</figcaption>
                          </figure>
                        ))}
                      </div>
                    </div>
                  ) : null}
                  {pv?.bank ? <Sounds path={pv?.path} /> : null}
                  {pv?.snd ? (
                    <div className="p-4.5 grid gap-3">
                      {(pv?.pics || []).map((w: any, i: number) => (
                        <div key={keyOf(w, i)}>
                          <div className="text-[13px] text-mid mb-1.5" data-nt="1">
                            {w.n}
                          </div>
                          <audio controls src={at(w.src)} controlsList="nodownload" />
                        </div>
                      ))}
                    </div>
                  ) : null}
                  {pv?.txt ? (
                    <div className="sc h-full">
                      <pre className="sheet px-4 py-3.5">{pv?.text}</pre>
                    </div>
                  ) : null}
                  {pv?.hex ? (
                    <div className="h-full overflow-auto px-3.5 py-3 box-border">
                      <table className="hexa">
                        <tbody>
                          {(pv?.rows || []).map((r: any, i: number) => (
                            <tr key={keyOf(r, i)}>
                              <td data-nt="1">{r.a}</td>
                              <td data-nt="1">{r.b}</td>
                              <td data-nt="1">{r.c}</td>
                            </tr>
                          ))}
                        </tbody>
                      </table>
                      {pv?.mb ? (
                        <div className="flex gap-2 mt-3">
                          <button
                            className="hb px-3.75 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 whitespace-nowrap h-9"
                            type="button"
                            onClick={pv?.prev}
                          >
                            Earlier
                          </button>
                          <button
                            className="hb px-3.75 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 whitespace-nowrap h-9"
                            type="button"
                            onClick={pv?.next}
                          >
                            Further
                          </button>
                        </div>
                      ) : null}
                    </div>
                  ) : null}
                  {pv?.msg ? (
                    <div className="h-full grid place-items-center p-4.5 box-border text-center text-mid leading-[1.5]">
                      <span>{pv?.mt}</span>
                    </div>
                  ) : null}
                  {pv?.rel ? (
                    <div className="sc h-full p-2 box-border">
                      {(pv?.like || []).map((r: any, i: number) => (
                        <button key={keyOf(r, i)} className="rw h-9.5 px-2.5 py-0 rounded-lg gap-2.5" type="button" onClick={r.go}>
                          <span className="flex-1 min-w-0 overflow-hidden text-ellipsis whitespace-nowrap" data-nt="1">
                            {r.n}
                          </span>
                          <span className="text-[13px] text-mid">{r.t}</span>
                        </button>
                      ))}
                    </div>
                  ) : null}
                </div>
              ) : null}
            </main>
            {pv?.plain ? (
              <aside className="side sc w-85 flex-none box-border bg-side border-l border-l-s4" aria-label="Parts">
                <div>
                  {pv?.hasParts ? (
                    <>
                      <div className="flex items-center gap-2 px-4.5 py-2.5 border-b border-b-s4">
                        <h2 className="m-0 text-[15px] font-semibold">Parts</h2>
                        <span className="flex-1 text-[13px] text-mid">{pv?.fit}</span>
                        <button
                          className="hi h-9.5 px-2.75 py-0 border-0 rounded-[9px] bg-transparent text-tx text-[13px] font-medium flex items-center gap-2 flex-none whitespace-nowrap"
                          type="button"
                          onClick={pv?.all}
                        >
                          <Icon name="rotate-ccw" size={15} line={1.75} />
                          Show all
                        </button>
                      </div>
                      <div className="px-2.5 pt-2 pb-3 border-b border-b-s4">
                        {(pv?.pl || []).map((o: any, i: number) => (
                          <label key={keyOf(o, i)} className="rw h-9.5 px-2 py-0 box-border gap-2.75 rounded-lg cursor-pointer">
                            <input type="checkbox" checked={o.on} onChange={o.go} />
                            <span className="flex-1 min-w-0 overflow-hidden text-ellipsis whitespace-nowrap" data-nt="1">
                              {o.t}
                            </span>
                          </label>
                        ))}
                      </div>
                    </>
                  ) : null}
                  <dl className="mx-4.5 mt-3.5 mb-2">
                    {(pv?.facts || []).map((r: any, i: number) => (
                      <div key={keyOf(r, i)} className="flex px-0 py-1.5 text-[14px]">
                        <dt className="w-26 flex-none text-mid">{r.n}</dt>
                        <dd className="m-0 min-w-0 wrap-anywhere">{r.w}</dd>
                      </div>
                    ))}
                  </dl>
                  <div className="duo gap-2 px-4.5 pt-1.5 pb-5">
                    {pv?.ed ? (
                      <>
                        <button
                          className="hb h-10 px-3.75 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 whitespace-nowrap"
                          type="button"
                          onClick={pv?.edit}
                        >
                          <Icon name="pencil" size={18} line={1.75} />
                          Edit a copy
                        </button>
                        <button
                          className="hb h-10 px-3.75 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 whitespace-nowrap"
                          type="button"
                          onClick={pv?.repl}
                        >
                          Replace
                        </button>
                      </>
                    ) : null}
                    <button
                      className="hb h-10 px-3.75 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 whitespace-nowrap"
                      type="button"
                      onClick={pv?.save}
                    >
                      <Icon name="down" size={17} />
                      Save a copy
                    </button>
                    <button
                      className="hb h-10 px-3.75 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 whitespace-nowrap"
                      type="button"
                      onClick={pv?.orig}
                    >
                      Save raw
                    </button>
                    {pv?.map ? (
                      <button
                        className="hb h-10 px-3.75 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 whitespace-nowrap [grid-column:1_/_-1]"
                        type="button"
                        onClick={pv?.onMap}
                      >
                        Show on the map
                      </button>
                    ) : null}
                    {pv?.far ? (
                      <button
                        className="hb h-10 px-3.75 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 whitespace-nowrap [grid-column:1_/_-1]"
                        type="button"
                        onClick={pv?.show}
                      >
                        Show in Explorer
                      </button>
                    ) : null}
                  </div>
                </div>
              </aside>
            ) : null}
          </>
        ) : null}
        {is?.mi ? (
          <>
            <nav className="side w-61 flex-none box-border bg-side border-r border-r-s4 px-0 py-1.5" aria-label="Mining">
              <button className={str`${mn?.archives?.c} h-9.5 px-4.5 py-0 font-medium`} type="button" onClick={mn?.archives?.go}>
                Archives
              </button>
              <button className={str`${mn?.types?.c} h-9.5 px-4.5 py-0 font-medium`} type="button" onClick={mn?.types?.go}>
                File types
              </button>
              <button className={str`${mn?.changed?.c} h-9.5 px-4.5 py-0 font-medium`} type="button" onClick={mn?.changed?.go}>
                Changes
              </button>
              <div className="px-2.5 pt-4.5 pb-0">
                <div className="px-2 pt-0 pb-2 text-[13px] text-mid">{gv}</div>
                <button
                  className="hi h-9.5 border-0 rounded-[9px] bg-transparent text-tx text-[13px] font-medium flex items-center gap-2 flex-none whitespace-nowrap px-2 py-0"
                  type="button"
                  onClick={again}
                >
                  <Icon name="rotate-ccw" size={15} line={1.75} />
                  Read again
                </button>
              </div>
            </nav>
            <main className="flex-1 min-w-0 min-h-0 flex flex-col">
              <div className="flex items-center gap-3 min-h-12 px-5 py-0 box-border border-b border-b-s4 flex-none">
                <h1 className="m-0 text-[15px] font-semibold">{mi?.t}</h1>
                <span className="flex gap-5 ml-2">
                  {(mi?.sum || []).map((s: any, i: number) => (
                    <span key={keyOf(s, i)} className="text-[13px] text-mid whitespace-nowrap">
                      <span className="mono text-t2">{s.n}</span>
                      {str` ${s.t}`}
                    </span>
                  ))}
                </span>
                <span className="flex-1" />
                <button
                  className="hi h-9.5 px-2.75 py-0 border-0 rounded-[9px] bg-transparent text-tx text-[13px] font-medium flex items-center gap-2 flex-none whitespace-nowrap"
                  type="button"
                  onClick={mi?.csv}
                  disabled={mi?.no}
                >
                  <Icon name="file-down" size={16} line={1.75} />
                  CSV
                </button>
              </div>
              <div className="sc flex-1 min-h-0 px-5 pt-1.5 pb-6">
                <div>
                  {(mi?.rows || []).map((a: any, i: number) => (
                    <section key={keyOf(a, i)} className="pt-3.5">
                      <div className="flex items-baseline gap-3.5 pb-2">
                        <h2 className="m-0 text-[15px] font-semibold text-pk min-w-0 wrap-anywhere" data-nt="1">
                          {a.n}
                        </h2>
                        <span className="mono text-[13px] text-mid whitespace-nowrap">{a.s}</span>
                        <span className="mono text-[13px] text-mid">{a.r}</span>
                      </div>
                      <div className="h-2 rounded-sm bg-s3 overflow-hidden">
                        <div className="h-2 min-w-0.5 rounded-sm bg-a3" style={{ width: a.w }} />
                      </div>
                      {a.x ? <p className="mx-0 mt-2 mb-0 text-[13px] text-mid leading-[1.5]">{a.x}</p> : null}
                    </section>
                  ))}
                  {none ? <p className="mx-5 my-12 text-center text-mid">{none}</p> : null}
                </div>
              </div>
            </main>
          </>
        ) : null}
      </div>
      <footer className="flex flex-wrap items-center gap-x-4 gap-y-1 min-h-9.5 px-4.5 py-0 box-border border-t border-t-s4 text-[13px] text-mid flex-none">
        {err ? (
          <>
            <span className="flex items-center gap-2 text-[#ff9a8a]" role="status">
              <Icon name="x-b" size={15} line={1.75} />
              {err}
            </span>
            <button
              className="hi px-2.75 py-0 border-0 rounded-[9px] bg-transparent text-tx text-[13px] font-medium flex items-center gap-2 flex-none whitespace-nowrap h-7.5"
              type="button"
              onClick={read}
            >
              Try again
            </button>
            <button
              className="hi px-2.75 py-0 border-0 rounded-[9px] bg-transparent text-tx text-[13px] font-medium flex items-center gap-2 flex-none whitespace-nowrap h-7.5"
              type="button"
              onClick={noErr}
            >
              Dismiss
            </button>
          </>
        ) : null}
        <span>{foot}</span>
        <span className="flex-1" />
        <span>{known}</span>
        <span>{k.build}</span>
      </footer>
    </div>
  );
}
