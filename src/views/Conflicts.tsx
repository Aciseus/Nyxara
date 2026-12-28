import { Icon } from '../components/Icon';
import { WindowButtons } from '../components/WindowButtons';
import { Cover, keyOf } from '../lib/nx';
import type { Shown } from '../lib/page';

/* Files that several mods bring. */
export function Conflicts({
  v: {
    again,
    an,
    art,
    auto,
    autoGo,
    autoT,
    bad,
    bn,
    clear,
    done,
    fix,
    fo,
    foot,
    frm,
    ft,
    fturn,
    fv,
    fx,
    is,
    k,
    lines,
    n,
    nobad,
    nodone,
    open,
    rows,
    rx,
    save,
    saveLabel,
    sides,
    sum,
    vk,
    who,
  },
}: Shown) {
  return (
    <div className="pg flex-[999_1_600px] min-w-0 min-h-0 max-h-full flex flex-col">
      <WindowButtons k={k} />
      <header className="flex flex-wrap items-center gap-2.5 px-7 pt-1 pb-4.5 flex-none">
        <div className="flex-[1_1_200px]">
          <h1 className="m-0 text-[28px] font-semibold tracking-[-0.03em]">Conflicts</h1>
          <p className="mx-0 mt-1.5 mb-0 text-mid">Two mods that change the same file can’t both win. Pick what you want to keep.</p>
        </div>
        <button
          className="hb h-11 px-4 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
          type="button"
          onClick={again}
        >
          <Icon name="rotate-ccw" size={17} line={1.75} />
          Check again
        </button>
      </header>
      <div className="cols flex-1 min-h-0 flex flex-wrap gap-6 px-7 py-0">
        <nav className="sc flex-[1_1_270px] flex flex-col gap-5.5" aria-label="Conflicts">
          <div>
            <h2 className="m-0 mb-1.5 ml-3.5 text-[13px] font-normal text-mid">Needs a decision</h2>
            {(open || []).map((r: any, i: number) => (
              <button key={keyOf(r, i)} className={r.c} type="button" onClick={r.go}>
                <Icon name="tri" size={20} />
                <span className="min-w-0">
                  <span className="block font-medium" data-nt="1">
                    {r.n}
                  </span>
                  <span className="block text-[13px] text-mid mt-0.5">{r.x}</span>
                </span>
              </button>
            ))}
            {clear ? <p className="mx-3.5 my-1.5 text-mid">Nothing left to decide.</p> : null}
          </div>
          <div>
            <h2 className="m-0 mb-1.5 ml-3.5 text-[13px] font-normal text-mid">Not compatible</h2>
            {(bad || []).map((r: any, i: number) => (
              <button key={keyOf(r, i)} className={r.c} type="button" onClick={r.go}>
                <Icon name="alert" size={20} />
                <span className="min-w-0">
                  <span className="block font-medium" data-nt="1">
                    {r.n}
                  </span>
                  <span className="block text-[13px] text-mid mt-0.5">{r.x}</span>
                </span>
              </button>
            ))}
            {nobad ? <p className="mx-3.5 my-1.5 text-mid">Everything fits your game version.</p> : null}
          </div>
          <div>
            <h2 className="m-0 mb-1.5 ml-3.5 text-[13px] font-normal text-mid">Settled</h2>
            {(done || []).map((r: any, i: number) => (
              <button key={keyOf(r, i)} className={r.c} type="button" onClick={r.go}>
                <Icon name="check" size={20} line={1.75} />
                <span className="min-w-0">
                  <span className="block font-medium" data-nt="1">
                    {r.n}
                  </span>
                  <span className="block text-[13px] text-mid mt-0.5">{r.x}</span>
                </span>
              </button>
            ))}
            {nodone ? <p className="mx-3.5 my-1.5 text-mid">No mods share a file.</p> : null}
          </div>
        </nav>
        <main className="sc flex-[999_1_560px] min-w-0 rounded-[20px] bg-card px-6.5 py-6 box-border flex flex-col gap-5" data-fade={vk}>
          {is?.time ? (
            <>
              <div className="flex flex-wrap items-center gap-3">
                <div className="flex-[1_1_260px]">
                  <h2 className="mono m-0 text-[20px] font-medium" data-nt="1">
                    {n}
                  </h2>
                  <p className="mx-0 mt-1.75 mb-0 text-mid leading-[1.5]">{who}</p>
                </div>
              </div>
              <div className="flex flex-wrap gap-3">
                {(sides || []).map((m: any, i: number) => (
                  <div key={keyOf(m, i)} className="flex-[1_1_240px] flex items-center gap-3.5 p-3.5 rounded-[14px] bg-s3">
                    <span className="w-13 h-13 rounded-xl overflow-hidden flex-none block">
                      <Cover width="100%" height="52" art={m.art} />
                    </span>
                    <div className="flex-1 min-w-0">
                      <div className="font-semibold text-[15px]" data-nt="1">
                        {m.n}
                      </div>
                      <div className="text-[13px] text-mid mt-0.5">{m.x}</div>
                    </div>
                    <button
                      className="hb h-10 px-4.5 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
                      type="button"
                      onClick={m.use}
                    >
                      Use all
                    </button>
                  </div>
                ))}
              </div>
              {lines ? (
                <div className="overflow-x-auto">
                  <table className="w-full min-w-130 border-separate [border-spacing:0_6px] table-fixed">
                    <thead>
                      <tr>
                        <th className="w-[36%] h-10 text-left text-[13px] font-normal text-mid px-2 py-0" scope="col">
                          Or pick line by line
                        </th>
                        <th className="w-[32%] h-10 text-left text-[13px] font-normal text-mid px-2 py-0" scope="col" data-nt="1">
                          {an}
                        </th>
                        <th className="w-[32%] h-10 text-left text-[13px] font-normal text-mid px-2 py-0" scope="col" data-nt="1">
                          {bn}
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      {(rows || []).map((r: any, i: number) => (
                        <tr key={keyOf(r, i)}>
                          <th className="mono text-left font-normal px-2 py-0" scope="row">
                            {r.n}
                          </th>
                          <td className="px-1 py-0">
                            <button className={r.ac} type="button" data-nt="1" aria-pressed={r.a1} onClick={r.ga}>
                              {r.a}
                              <Icon name="check" size={16} line={2.2} />
                            </button>
                          </td>
                          <td className="px-1 py-0">
                            <button className={r.bc} type="button" data-nt="1" aria-pressed={r.b1} onClick={r.gb}>
                              {r.b}
                              <Icon name="check" size={16} line={2.2} />
                            </button>
                          </td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              ) : null}
              <div className="mt-auto flex flex-wrap items-center gap-3">
                <span className="flex-[1_1_220px] text-mid leading-[1.5]">{sum}</span>
                {auto ? (
                  <button
                    className="hb h-12 px-4.5 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium"
                    type="button"
                    onClick={autoGo}
                  >
                    {autoT}
                  </button>
                ) : null}
                {lines ? (
                  <button
                    className="hb lt h-12 border-0 rounded-[10px] bg-prim text-on text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border px-5.5 py-0"
                    type="button"
                    onClick={save}
                  >
                    {saveLabel}
                  </button>
                ) : null}
              </div>
            </>
          ) : null}
          {is?.field ? (
            <>
              <div className="flex items-center gap-4">
                <span className="w-16 h-16 rounded-[14px] overflow-hidden flex-none block">
                  <Cover width="100%" height="64" art={art} />
                </span>
                <div>
                  <h2 className="m-0 font-semibold tracking-[-0.02em] text-[20px]" data-nt="1">
                    {n}
                  </h2>
                  <p className="mx-0 mt-1.5 mb-0 text-mid">{fv}</p>
                </div>
              </div>
              <p className="m-0 max-w-[60ch] leading-[1.6] text-t2">{fx}</p>
              <div className="flex flex-wrap gap-2.5">
                {fo ? (
                  <button
                    className="hb lt h-11 px-4.5 py-0 border-0 rounded-[10px] bg-prim text-on text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
                    type="button"
                    onClick={fix}
                  >
                    Look for an update
                  </button>
                ) : null}
                <button
                  className="hb h-11 px-4.5 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
                  type="button"
                  onClick={fturn}
                >
                  {ft}
                </button>
                <button
                  className="hb h-11 px-4 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
                  type="button"
                  onClick={frm}
                >
                  <Icon name="trash" size={17} />
                  Uninstall
                </button>
              </div>
            </>
          ) : null}
          {is?.road ? (
            <>
              <div>
                <h2 className="m-0 font-semibold tracking-[-0.02em] text-[20px]" data-nt="1">
                  {n}
                </h2>
                <p className="mx-0 mt-2 mb-0 text-t2 leading-[1.6] max-w-[60ch]">{rx}</p>
              </div>
              <div>
                <a
                  className="hb h-11 px-4.5 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
                  href="#library"
                >
                  Change load order
                </a>
              </div>
            </>
          ) : null}
          {is?.none ? <p className="m-auto text-mid">Nothing to see here. Your mods fit together.</p> : null}
        </main>
      </div>
      <footer className="flex flex-wrap justify-between gap-x-4 gap-y-1 px-7 py-3 text-[13px] text-mid flex-none">
        <span>{foot}</span>
        <span>{k.build}</span>
      </footer>
    </div>
  );
}
