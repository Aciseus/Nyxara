import { Icon } from '../components/Icon';
import { Cover, keyOf, str } from '../lib/nx';
import type { Shown } from '../lib/page';

/* The window about a mod that is about to be installed. */
export function Install({ v: { k } }: Shown) {
  return (
    <>
      {k.ins?.on ? (
        <div className={k.ins?.mk} onClick={k.ins?.out}>
          <div className="is" ref={k.ins?.ref} role="dialog" aria-modal="true" aria-label={k.ins?.aria}>
            <div className="ih">
              <Cover className="flex-none rounded-xl" aria-hidden="true" width="112" height="76" art={k.ins?.art} />
              <div className="flex-1 min-w-0">
                <div className="flex flex-wrap items-center gap-x-2.5 gap-y-1.5">
                  <h2 className="m-0 text-[22px] font-semibold tracking-[-0.025em] wrap-anywhere" data-nt="1">
                    {k.ins?.n}
                  </h2>
                  {k.ins?.hv ? <span className="tg">{k.ins?.v}</span> : null}
                </div>
                <div className="mt-1.25 text-mid">{k.ins?.by}</div>
              </div>
              <button className="tx m-0 self-start" type="button" aria-label="Close" onClick={k.ins?.hide}>
                <Icon name="x-b" size={18} line={2} />
              </button>
            </div>
            <div className="sc ib">
              <div data-fade={k.ins?.ph}>
                {k.ins?.ready ? (
                  <div>
                    <h3 className="m-0 text-[19px] font-semibold tracking-[-0.02em]">Ready to install</h3>
                    <p className="mx-0 mt-1.25 mb-0 text-mid">Here's what Nyxara will do.</p>
                    <div className="ig">
                      {(k.ins?.facts || []).map((r: any, i: number) => (
                        <div key={keyOf(r, i)}>
                          <span>{r.n}</span>
                          <span>{r.w}</span>
                        </div>
                      ))}
                    </div>
                    {k.ins?.pick ? (
                      <div className="mx-0 mt-0 mb-4.5">
                        <h4 className="mx-0 mt-0 mb-2 text-[14px] font-medium">{k.ins?.lt}</h4>
                        <div className="grid gap-1.5" data-nt="1">
                          {(k.ins?.list || []).map((o: any, i: number) => (
                            <button key={keyOf(o, i)} className={o.c} type="button" aria-pressed={o.on} onClick={o.go}>
                              <i />
                              <span className="flex-1 min-w-0 text-left wrap-anywhere">{o.n}</span>
                              <span className="text-mid text-[13px]">{o.x}</span>
                            </button>
                          ))}
                        </div>
                      </div>
                    ) : null}
                    {k.ins?.run ? (
                      <div className="iw warn items-center mx-0 mt-0 mb-2.5" role="alert">
                        <Icon name="triangle-alert" size={19} line={2} />
                        <span className="flex-1">The game is running. Close it before you install.</span>
                        <button className="mb h-9.5 px-3.5 py-0" type="button" onClick={k.ins?.stopGame}>
                          Stop game
                        </button>
                      </div>
                    ) : null}
                    <div className="mb-4.5">
                      {(k.ins?.notes || []).map((r: any, i: number) => (
                        <div key={keyOf(r, i)} className={r.c}>
                          {r.warn ? <Icon name="triangle-alert" size={18} line={2} /> : null}
                          {r.ok ? <Icon name="check" size={18} line={2.2} /> : null}
                          <span>{r.t}</span>
                        </div>
                      ))}
                    </div>
                    {k.ins?.any ? (
                      <div className="ix">
                        <button className="ic" type="button" aria-expanded={k.ins?.o?.a} onClick={k.ins?.t?.a}>
                          <Icon name="cdn" size={17} line={2} />
                          <span>Files already there</span>
                          <span>{k.ins?.s?.a}</span>
                        </button>
                        <div className={k.ins?.f?.a}>
                          <div>
                            {(k.ins?.there || []).map((r: any, i: number) => (
                              <div key={keyOf(r, i)} className="il">
                                <span className="mono">{r.n}</span>
                                <span>{r.x}</span>
                                <span className="kr" role="group" aria-label={r.lab}>
                                  <button className={r.kc} type="button" aria-pressed={r.keep} onClick={r.k}>
                                    Keep
                                  </button>
                                  <button className={r.rc} type="button" aria-pressed={r.rep} onClick={r.r}>
                                    Replace
                                  </button>
                                </span>
                              </div>
                            ))}
                            <div className="h-2.5" />
                          </div>
                        </div>
                      </div>
                    ) : null}
                    {k.ins?.hf ? (
                      <div className="ix">
                        <button className="ic" type="button" aria-expanded={k.ins?.o?.b} onClick={k.ins?.t?.b}>
                          <Icon name="cdn" size={17} line={2} />
                          <span>{k.ins?.count}</span>
                          <span>{k.ins?.s?.b}</span>
                        </button>
                        <div className={k.ins?.f?.b}>
                          <div>
                            {(k.ins?.files || []).map((r: any, i: number) => (
                              <div key={keyOf(r, i)} className="il">
                                <span className="mono">{r.n}</span>
                                <span>{r.x}</span>
                                <span>{r.z}</span>
                              </div>
                            ))}
                            <div className="h-2.5" />
                          </div>
                        </div>
                      </div>
                    ) : null}
                    {k.ins?.hd ? (
                      <div className="ix">
                        <button className="ic" type="button" aria-expanded={k.ins?.o?.c} onClick={k.ins?.t?.c}>
                          <Icon name="cdn" size={17} line={2} />
                          <span>Not installed</span>
                          <span>{k.ins?.s?.c}</span>
                        </button>
                        <div className={k.ins?.f?.c}>
                          <div>
                            {(k.ins?.docs || []).map((r: any, i: number) => (
                              <div key={keyOf(r, i)} className="il">
                                <span className="mono">{r.n}</span>
                                <span>{r.x}</span>
                              </div>
                            ))}
                            <div className="h-2.5" />
                          </div>
                        </div>
                      </div>
                    ) : null}
                  </div>
                ) : null}
                {k.ins?.work ? (
                  <div>
                    <div className="flex items-baseline gap-3">
                      <h3 className="flex-1 m-0 text-[19px] font-semibold tracking-[-0.02em]">{k.ins?.wt}</h3>
                      <span className="text-[24px] font-semibold tabular-nums">{str`${k.ins?.p}%`}</span>
                    </div>
                    <p className="mx-0 mt-1.25 mb-0 text-mid tabular-nums">{k.ins?.wx}</p>
                    <div
                      className="h-2 mx-0 mt-5 mb-4 rounded-sm overflow-hidden bg-s4"
                      role="progressbar"
                      aria-label="Install progress"
                      aria-valuemin={0}
                      aria-valuemax={100}
                      aria-valuenow={k.ins?.p}
                    >
                      <div
                        className="h-2 rounded-sm bg-ac [transform-origin:0_50%] [transition:transform_.3s_linear]"
                        style={{ transform: str`scaleX(${k.ins?.ps})` }}
                      />
                    </div>
                    {(k.ins?.steps || []).map((r: any, i: number) => (
                      <div key={keyOf(r, i)} className={r.c}>
                        <i>
                          {r.ok ? <Icon name="check" size={14} line={3} /> : null}
                          {r.on ? (
                            <svg
                              className="ks"
                              aria-hidden="true"
                              width="22"
                              height="22"
                              viewBox="0 0 22 22"
                              fill="none"
                              stroke="currentColor"
                              strokeWidth="2.500"
                              strokeLinecap="round"
                            >
                              <path d="M11 2a9 9 0 0 1 9 9" />
                            </svg>
                          ) : null}
                        </i>
                        <span>{r.t}</span>
                        <span>{r.x}</span>
                      </div>
                    ))}
                  </div>
                ) : null}
                {k.ins?.done ? (
                  <div className="text-center px-0 pt-6.5 pb-7.5">
                    <div className="idn">
                      <svg
                        aria-hidden="true"
                        width="38"
                        height="38"
                        viewBox="0 0 24 24"
                        fill="none"
                        stroke="currentColor"
                        strokeWidth="2.600"
                        strokeLinecap="round"
                        strokeLinejoin="round"
                      >
                        <path d="M20 6 9 17l-5-5" />
                      </svg>
                    </div>
                    <h3
                      className="mx-0 mt-5.5 mb-0 text-[26px] font-semibold tracking-[-0.03em]"
                      data-nt="1"
                    >{str`${k.ins?.n} is installed`}</h3>
                    <p className="mx-auto mt-2 mb-0 max-w-130 leading-[1.55] text-t2 whitespace-pre-line wrap-anywhere">{k.ins?.dx}</p>
                  </div>
                ) : null}
              </div>
            </div>
            {k.ins?.ready ? (
              <div className="if">
                <button className="mb w px-7 py-0" type="button" data-f="1" disabled={k.ins?.no} onClick={k.ins?.go}>
                  {k.ins?.gl}
                </button>
                <button className="mb" type="button" onClick={k.ins?.hide}>
                  Cancel
                </button>
                {k.ins?.web ? (
                  <button className="ilk" type="button" onClick={k.ins?.page}>
                    See the mod page
                    <Icon name="arrow-up-right" size={15} line={2} />
                  </button>
                ) : null}
              </div>
            ) : null}
            {k.ins?.work ? (
              <div className="if">
                <button className="mb" type="button" data-f="1" onClick={k.ins?.hide}>
                  Hide
                </button>
                <button className="mb" type="button" onClick={k.ins?.stop}>
                  Stop
                </button>
                <span className="text-mid text-[13px]">You can hide this. It keeps going.</span>
              </div>
            ) : null}
            {k.ins?.done ? (
              <div className="if justify-center">
                {k.ins?.web ? (
                  <a className="mb w flex items-center no-underline" data-f="1" href="#library">
                    See my mods
                  </a>
                ) : null}
                <button className="mb" type="button" onClick={k.ins?.folder}>
                  Open folder
                </button>
                <button className="mb" type="button" onClick={k.ins?.hide}>
                  Close
                </button>
              </div>
            ) : null}
          </div>
        </div>
      ) : null}
    </>
  );
}
