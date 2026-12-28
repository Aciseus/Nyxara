import { Icon } from '../components/Icon';
import { keyOf } from '../lib/nx';
import type { Shown } from '../lib/page';

/* What lies above every page: questions and messages. */
export function Over({ v: { k } }: Shown) {
  return (
    <>
      <div className={k.tpos} role="status" aria-live="polite">
        {(k.toasts || []).map((t: any, i: number) => (
          <div key={keyOf(t, i)} className={t.c} style={{ order: t.ord }}>
            <div>
              <div className="to" onMouseEnter={t.hold} onMouseLeave={t.let}>
                {t.ok ? <Icon name="check" size={19} line={2.2} /> : null}
                {t.warn ? (
                  <span className="text-a3 grid">
                    <Icon name="triangle-alert" size={19} line={2} />
                  </span>
                ) : null}
                {t.load ? (
                  <svg
                    className="ks flex-none"
                    aria-hidden="true"
                    width="19"
                    height="19"
                    viewBox="0 0 18 18"
                    fill="none"
                    stroke="var(--a3)"
                    strokeWidth="2"
                    strokeLinecap="round"
                  >
                    <path d="M9 2a7 7 0 1 1-6.500 4.500" />
                  </svg>
                ) : null}
                <div className="flex-1 min-w-0">
                  <div className="font-semibold leading-[1.35]">{t.t}</div>
                  {t.has ? <div className="mt-0.75 text-[13px] leading-[1.45] text-t2 wrap-anywhere">{t.x}</div> : null}
                </div>
                {t.un ? (
                  <button className="tx" type="button" onClick={t.undo}>
                    Undo
                  </button>
                ) : null}
                <button className="tx" type="button" aria-label="Dismiss" onClick={t.bye}>
                  <Icon name="x-b" size={16} line={2} />
                </button>
              </div>
            </div>
          </div>
        ))}
      </div>
      {k.ask?.on ? (
        <div className={k.ask?.mk} onClick={k.ask?.out}>
          <div className="mo" ref={k.ask?.ref} role="alertdialog" aria-modal="true" aria-labelledby="mot" aria-describedby="mox">
            {k.ask?.two ? (
              <button className="tx absolute right-4 top-6 m-0" type="button" aria-label="Cancel" onClick={k.ask?.no}>
                <Icon name="x-b" size={18} line={2} />
              </button>
            ) : null}
            <h2 className="m-0 pr-8.5 text-[22px] leading-[1.25] font-semibold tracking-[-0.025em] wrap-anywhere" id="mot">
              {k.ask?.t}
            </h2>
            <p className="mx-0 mt-2.5 mb-0 text-[15px] leading-[1.55] text-t2 whitespace-pre-line" id="mox">
              {k.ask?.x}
            </p>
            {k.ask?.inp ? (
              <label className="flex items-center h-11.5 mt-4.5 px-3.5 py-0 rounded-xl bg-bg">
                <input
                  className="flex-1 min-w-0 border-0 [outline:0] bg-transparent text-tx text-[15px] [cursor:text]"
                  type="text"
                  aria-label={k.ask?.lab}
                  value={k.ask?.v}
                  onChange={k.ask?.onV}
                  onKeyDown={k.ask?.key}
                />
              </label>
            ) : null}
            {k.ask?.code ? (
              <div className="mono pick mt-4.5 px-4 py-3.5 rounded-xl bg-bg text-[14px] leading-[1.5] wrap-anywhere" data-nt="1">
                {k.ask?.code}
              </div>
            ) : null}
            {k.ask?.list ? (
              <div className="mt-4 flex flex-col gap-0.5">
                {(k.ask?.opts || []).map((o: any, i: number) => (
                  <button key={keyOf(o, i)} className={o.c} type="button" aria-pressed={o.on} onClick={o.go}>
                    <i />
                    {o.t}
                  </button>
                ))}
              </div>
            ) : null}
            {k.ask?.sp ? (
              <div className="mt-4.5 grid grid-cols-[1fr_1fr] gap-x-5 gap-y-3.5">
                {(k.ask?.specs || []).map((r: any, i: number) => (
                  <div key={keyOf(r, i)} className="min-w-0">
                    <div className="text-[13px] text-mid">{r.n}</div>
                    <div className="mt-0.75 font-medium leading-[1.35] wrap-anywhere">{r.w}</div>
                  </div>
                ))}
              </div>
            ) : null}
            {k.ask?.has ? (
              <div className="mt-4.5 px-4 py-1 rounded-[14px] bg-bg">
                <div className="sc max-h-58">
                  <div>
                    {(k.ask?.rows || []).map((r: any, i: number) => (
                      <div key={keyOf(r, i)} className="flex items-center gap-3 min-h-10.5">
                        <span className="flex-1 min-w-0 font-medium overflow-hidden text-ellipsis whitespace-nowrap">{r.n}</span>
                        <span className="text-[13px] text-mid whitespace-nowrap">{r.w}</span>
                      </div>
                    ))}
                  </div>
                </div>
              </div>
            ) : null}
            {k.ask?.two ? (
              <div className="two">
                <button className="mb" type="button" data-f="2" onClick={k.ask?.goAlt}>
                  {k.ask?.alt}
                </button>
                <button className={k.ask?.yc} type="button" data-f="3" onClick={k.ask?.yes}>
                  {k.ask?.yl}
                </button>
              </div>
            ) : null}
            {k.ask?.one ? (
              <div className="flex flex-wrap justify-end gap-2.5 mt-6">
                {k.ask?.can ? (
                  <button className="mb" type="button" data-f="2" onClick={k.ask?.no}>
                    {k.ask?.nol}
                  </button>
                ) : null}
                <button className={k.ask?.yc} type="button" data-f="3" disabled={k.ask?.dis} onClick={k.ask?.yes}>
                  {k.ask?.yl}
                </button>
              </div>
            ) : null}
          </div>
        </div>
      ) : null}
    </>
  );
}
