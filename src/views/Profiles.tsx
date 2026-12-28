import { Icon } from '../components/Icon';
import { WindowButtons } from '../components/WindowButtons';
import { keyOf, str } from '../lib/nx';
import { at } from '../lib/api';
import type { Shown } from '../lib/page';

/* Separate sets of mods. */
export function Profiles({
  v: { bad, code, codeKey, create, dl, foot, from, getIt, getc, imp, k, list, name, newc, noCode, onCode, onName, openNew, ring },
}: Shown) {
  return (
    <div className="pg flex-[999_1_600px] min-w-0 min-h-0 max-h-full flex flex-col">
      <WindowButtons k={k} />
      <header className="flex flex-wrap items-center gap-2.5 px-7 pt-1 pb-4.5 flex-none">
        <div className="flex-[1_1_200px]">
          <h1 className="m-0 text-[28px] font-semibold tracking-[-0.03em]">Profiles</h1>
          <p className="mx-0 mt-1.5 mb-0 text-mid">Each profile keeps its own mods switched on, in its own order.</p>
        </div>
        <button
          className="hb h-11 px-4.5 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
          type="button"
          onClick={imp}
        >
          Import file
        </button>
        <button
          className="hb lt h-11 px-4 py-0 border-0 rounded-[10px] bg-prim text-on text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
          type="button"
          onClick={openNew}
        >
          <Icon name="plus" size={17} />
          New profile
        </button>
      </header>
      <main className="sc flex-1 min-h-0 px-7 pt-0.75 pb-5">
        <div>
          <section className="mb-4.5 rounded-[18px] bg-card px-5.5 py-5" aria-label="Get a shared profile">
            <div className="flex flex-wrap items-center gap-x-5 gap-y-3.5">
              <div className="flex-[1_1_280px]">
                <h2 className="m-0 text-[17px] font-semibold tracking-[-0.02em]">Got a code from a friend?</h2>
                <p className="mx-0 mt-1.25 mb-0 text-mid leading-[1.45]">
                  Paste it and Nyxara downloads their mods and sets the same load order.
                </p>
              </div>
              <div className="flex gap-2 flex-[0_1_auto]">
                <label
                  className="flex items-center w-53.5 h-11.5 px-4 py-0 box-border rounded-xl bg-bg [transition:box-shadow_.3s]"
                  style={{ boxShadow: str`inset 0 0 0 1px ${ring}` }}
                >
                  <input
                    className="in mono text-[16px] tracking-[.04em]"
                    type="text"
                    aria-label="Profile code"
                    placeholder="NYX-"
                    value={code}
                    spellCheck={false}
                    autoComplete="off"
                    onChange={onCode}
                    onKeyDown={codeKey}
                  />
                </label>
                <button
                  className="hb lt h-11.5 px-4.5 py-0 border-0 bg-prim text-on text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border rounded-xl"
                  type="button"
                  onClick={getIt}
                  disabled={noCode}
                >
                  Get profile
                </button>
              </div>
            </div>
            <div className={getc}>
              <div>
                <div className="pt-4.5">
                  <div className="flex items-center gap-3">
                    <div className="flex-1 min-w-0">
                      <div className="font-semibold text-[15px]">{dl?.t}</div>
                      <div className="mt-0.75 text-[13px] text-mid">{dl?.x}</div>
                    </div>
                    {dl?.busy ? (
                      <button
                        className="hb h-10 px-4.5 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
                        type="button"
                        onClick={dl?.stop}
                      >
                        Stop
                      </button>
                    ) : null}
                    {dl?.done ? (
                      <>
                        <button
                          className="hb h-10 px-4.5 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
                          type="button"
                          onClick={dl?.close}
                        >
                          Close
                        </button>
                        <button
                          className="hb lt h-10 px-4.5 py-0 border-0 rounded-[10px] bg-prim text-on text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
                          type="button"
                          onClick={dl?.use}
                        >
                          {dl?.ul}
                        </button>
                      </>
                    ) : null}
                  </div>
                  <div
                    className="h-1.5 mx-0 my-4 rounded-[3px] overflow-hidden bg-s4"
                    role="progressbar"
                    aria-label="Profile download"
                    aria-valuemin={0}
                    aria-valuemax={100}
                    aria-valuenow={dl?.p}
                  >
                    <div
                      className="h-1.5 rounded-[3px] w-full [transform-origin:0_50%] bg-[linear-gradient(90deg,_var(--a1),_var(--a2))] [transition:transform_.3s_linear]"
                      style={{ transform: str`scaleX(${dl?.s})` }}
                    />
                  </div>
                  <div className="grid grid-cols-[repeat(auto-fill,minmax(230px,1fr))] gap-x-6.5 gap-y-0.5">
                    {(dl?.rows || []).map((r: any, i: number) => (
                      <div key={keyOf(r, i)} className="flex items-center gap-2.5 min-h-9">
                        <span
                          className="flex-1 min-w-0 overflow-hidden text-ellipsis whitespace-nowrap [transition:opacity_.4s]"
                          data-nt="1"
                          style={{ opacity: r.o }}
                        >
                          {r.n}
                        </span>
                        <span className="mono text-[12px] text-mid">{r.w}</span>
                      </div>
                    ))}
                  </div>
                </div>
              </div>
            </div>
          </section>
        </div>
        <div className={newc}>
          <div>
            <form className="flex flex-wrap items-end gap-3 px-5.5 py-5 mb-4.5 rounded-[18px] bg-s3" onSubmit={create}>
              <div className="flex-[1_1_260px]">
                <span className="block mb-2 text-[13px] text-t2" id="pn">
                  Profile name
                </span>
                <label className="flex items-center h-11 px-3.5 py-0 rounded-[10px] bg-bg">
                  <input className="in" type="text" aria-labelledby="pn" value={name} onChange={onName} placeholder="Photo mode" />
                </label>
              </div>
              <div>
                <span className="block mb-2 text-[13px] text-t2">Start with</span>
                <div className="flex gap-2">
                  {(from || []).map((f: any, i: number) => (
                    <button key={keyOf(f, i)} className={str`${f.c} h-11`} type="button" onClick={f.go}>
                      {f.t}
                    </button>
                  ))}
                </div>
              </div>
              <button
                className="hb lt h-11 px-5 py-0 border-0 rounded-[10px] bg-prim text-on font-medium text-[14px]"
                type="submit"
                disabled={bad}
              >
                Create
              </button>
              <button
                className="hi h-11 px-4.5 py-0 border-0 rounded-[10px] bg-transparent text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
                type="button"
                onClick={openNew}
              >
                Cancel
              </button>
            </form>
          </div>
        </div>
        <div className="grid grid-cols-[repeat(auto-fill,minmax(350px,1fr))] gap-4.5">
          {(list || []).map((p: any, i: number) => (
            <article key={keyOf(p, i)} className={p.c}>
              <div className="pcv">
                <div className={p.art} aria-hidden="true">
                  {p.img ? <img src={at(p.img)} alt="" /> : null}
                </div>
                <div className="pcb">
                  {p.img ? (
                    <button type="button" aria-label="Remove picture" title="Remove picture" onClick={p.nop}>
                      <Icon name="image-off" size={16} line={1.75} />
                    </button>
                  ) : null}
                  <button type="button" onClick={p.pic}>
                    <Icon name="image-up" size={16} line={1.75} />
                    Change picture
                  </button>
                </div>
              </div>
              <div className="px-5 py-4.5 flex flex-col gap-3.5">
                <div className="flex items-baseline gap-2.5">
                  <h2 className="m-0 flex-1 text-[20px] font-semibold tracking-[-0.025em]" data-nt="1">
                    {p.n}
                  </h2>
                  {p.on ? <span className="text-[13px] font-medium">In use</span> : null}
                </div>
                <p className="m-0 text-mid leading-[1.5]">{p.x}</p>
                <div className="flex flex-wrap gap-2">
                  {p.on ? (
                    <button
                      className="hb lt h-11 px-4 py-0 border-0 rounded-[10px] bg-prim text-on text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap box-border flex-1"
                      type="button"
                      onClick={k.play}
                    >
                      <Icon name="play" size={17} />
                      {k.playText}
                    </button>
                  ) : null}
                  {p.off ? (
                    <button
                      className="hb h-11 px-4.5 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap box-border flex-1"
                      type="button"
                      onClick={p.use}
                    >
                      Use this profile
                    </button>
                  ) : null}
                  <button
                    className="hi w-11 h-11 border-0 rounded-[10px] bg-s4 text-tx p-0 grid place-items-center"
                    type="button"
                    aria-label="Duplicate profile"
                    onClick={p.dup}
                  >
                    <Icon name="copy" size={18} line={1.75} />
                  </button>
                  <button
                    className="hi w-11 h-11 border-0 rounded-[10px] bg-s4 text-tx p-0 grid place-items-center flex-none"
                    type="button"
                    aria-label="Share profile"
                    onClick={p.share}
                  >
                    <Icon name="share-2" size={18} line={1.75} />
                  </button>
                  <button
                    className="hi w-11 h-11 border-0 rounded-[10px] bg-s4 text-tx p-0 grid place-items-center flex-none"
                    type="button"
                    aria-label="Save as a file"
                    onClick={p.file}
                  >
                    <Icon name="down" size={17} />
                  </button>
                  <button
                    className="hi w-11 h-11 border-0 rounded-[10px] bg-s4 text-tx p-0 grid place-items-center flex-none"
                    type="button"
                    aria-label="Rename profile"
                    onClick={p.ren}
                  >
                    <Icon name="pencil" size={18} line={1.75} />
                  </button>
                  <button
                    className="hi w-11 h-11 border-0 rounded-[10px] bg-s4 text-tx p-0 grid place-items-center flex-none"
                    type="button"
                    aria-label="Delete profile"
                    onClick={p.del}
                  >
                    <Icon name="trash" size={18} />
                  </button>
                </div>
              </div>
            </article>
          ))}
        </div>
      </main>
      <footer className="flex flex-wrap justify-between gap-x-4 gap-y-1 px-7 py-3 text-[13px] text-mid flex-none">
        <span>{foot}</span>
        <span>{k.build}</span>
      </footer>
    </div>
  );
}
