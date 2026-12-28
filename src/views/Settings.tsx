import { Icon } from '../components/Icon';
import { WindowButtons } from '../components/WindowButtons';
import { keyOf, str } from '../lib/nx';
import type { Shown } from '../lib/page';

/* The settings. */
export function Settings({
  v: {
    accent,
    chDl,
    chk,
    dataDir,
    dldir,
    fo,
    g,
    gdir,
    is,
    k,
    langs,
    lib,
    lic,
    miss,
    mvLib,
    o,
    onAccent,
    onQ,
    pc,
    q,
    recBusy,
    recGo,
    repDir,
    secs,
    sysLang,
    tc,
    test,
    tgo,
    ton,
    upx,
    vers,
    wipe,
  },
}: Shown) {
  return (
    <div className="pg flex-[999_1_600px] min-w-0 min-h-0 max-h-full flex flex-col">
      <WindowButtons k={k} />
      <header className="flex flex-wrap items-center gap-2.5 px-7 pt-1 pb-4.5 flex-none">
        <div className="flex-[1_1_200px]">
          <h1 className="m-0 text-[28px] font-semibold tracking-[-0.03em]">Settings</h1>
        </div>
        <label className="flex-[0_1_184px] min-w-0 flex items-center gap-2.5 h-11 px-3.5 py-0 box-border rounded-[10px] bg-s3 text-mid">
          <Icon name="search" size={17} line={1.75} />
          <input className="in" type="text" aria-label="Find a setting" placeholder="Find a setting" value={q} onChange={onQ} />
        </label>
        <button
          className="hb h-11 px-4 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
          type="button"
          onClick={wipe}
        >
          <Icon name="rotate-ccw" size={17} line={1.75} />
          Apply Default Settings
        </button>
        <button
          className="hb lt h-11 px-4 py-0 border-0 rounded-[10px] bg-prim text-on text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
          type="button"
          onClick={recGo}
          disabled={recBusy}
        >
          <Icon name="gauge" size={17} line={1.75} />
          Apply Recommended Settings
        </button>
      </header>
      <div className="cols flex-1 min-h-0 flex flex-wrap gap-6 px-7 py-0">
        <nav className="secs flex-[1_1_200px]" aria-label="Settings sections">
          {(secs || []).map((s: any, i: number) => (
            <button key={keyOf(s, i)} className={str`${s.c} font-medium`} type="button" onClick={s.go}>
              <svg
                className="sic"
                aria-hidden="true"
                width="18"
                height="18"
                viewBox="0 0 24 24"
                fill="none"
                stroke="currentColor"
                strokeWidth="1.75"
                strokeLinecap="round"
                strokeLinejoin="round"
              >
                <use href={s.ic} />
              </svg>
              <span className="flex-1">{s.t}</span>
            </button>
          ))}
        </nav>
        <main className="sc flex-[999_1_560px] min-w-0 p-0 pr-1 pb-7">
          <div className="max-w-195 p-0.75">
            {is?.General ? (
              <div data-fade="General">
                <h2 className="m-0 font-semibold tracking-[-0.02em] text-[22px] mb-2.5">General</h2>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Open Nyxara when Windows starts</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">Runs quietly in the tray</div>
                  </div>
                  <button
                    className={o?.boot?.c}
                    type="button"
                    role="switch"
                    aria-label="Open Nyxara when Windows starts"
                    aria-checked={o?.boot?.on}
                    onClick={o?.boot?.go}
                  >
                    <span />
                  </button>
                </div>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Keep running in the tray</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">Closing the window leaves Nyxara ready in the background</div>
                  </div>
                  <button
                    className={o?.tray?.c}
                    type="button"
                    role="switch"
                    aria-label="Keep running in the tray"
                    aria-checked={o?.tray?.on}
                    onClick={o?.tray?.go}
                  >
                    <span />
                  </button>
                </div>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Show the disclaimer every time</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">The page you see when Nyxara opens</div>
                  </div>
                  <button
                    className={o?.disc?.c}
                    type="button"
                    role="switch"
                    aria-label="Show the disclaimer every time"
                    aria-checked={o?.disc?.on}
                    onClick={o?.disc?.go}
                  >
                    <span />
                  </button>
                </div>
              </div>
            ) : null}
            {is?.Appearance ? (
              <div data-fade="Appearance">
                <h2 className="m-0 font-semibold tracking-[-0.02em] text-[22px] mb-2.5">Appearance</h2>
                <h3 className="mx-0 my-1 text-[15px] font-semibold">Theme</h3>
                <p className="mx-0 mt-0 mb-4 text-mid">Changes the whole app straight away.</p>
                <div className="grid grid-cols-[repeat(auto-fill,minmax(168px,1fr))] gap-3">
                  <button className={tc?.bw} type="button" aria-pressed={ton?.bw} onClick={tgo?.bw}>
                    <span
                      className="th-bw block h-26 rounded-xl overflow-hidden [background:radial-gradient(120%_90%_at_90%_0%,_color-mix(in_srgb,_var(--ac)_20%,_transparent),_transparent),_var(--bg)] relative"
                      aria-hidden="true"
                    >
                      <span className="absolute left-0 top-0 bottom-0 w-[30%] bg-s2" />
                      <span className="absolute left-[6%] top-4 w-[18%] h-3 rounded-sm bg-ac" />
                      <span className="absolute left-[6%] top-9.25 w-[14%] h-1.25 rounded-[3px] bg-mid" />
                      <span className="absolute left-[6%] top-12.5 w-[16%] h-1.25 rounded-[3px] bg-mid" />
                      <span className="absolute left-[37%] top-4 w-[34%] h-2.25 rounded-[3px] bg-tx" />
                      <span className="absolute left-[37%] right-[7%] top-9.5 h-7.5 rounded-[7px] bg-s4" />
                      <span className="absolute left-[37%] right-[7%] bottom-4 h-1.5 rounded-[3px] bg-[linear-gradient(90deg,_var(--a1),_var(--a2))]" />
                    </span>
                    <span className="flex items-center justify-between min-h-9.5 px-1.5 py-0">
                      Black and white{ton?.bw ? <Icon name="check" size={17} line={2.2} /> : null}
                    </span>
                  </button>
                  <button className={tc?.day} type="button" aria-pressed={ton?.day} onClick={tgo?.day}>
                    <span
                      className="th-day block h-26 rounded-xl overflow-hidden [background:radial-gradient(120%_90%_at_90%_0%,_color-mix(in_srgb,_var(--ac)_20%,_transparent),_transparent),_var(--bg)] relative"
                      aria-hidden="true"
                    >
                      <span className="absolute left-0 top-0 bottom-0 w-[30%] bg-s2" />
                      <span className="absolute left-[6%] top-4 w-[18%] h-3 rounded-sm bg-ac" />
                      <span className="absolute left-[6%] top-9.25 w-[14%] h-1.25 rounded-[3px] bg-mid" />
                      <span className="absolute left-[6%] top-12.5 w-[16%] h-1.25 rounded-[3px] bg-mid" />
                      <span className="absolute left-[37%] top-4 w-[34%] h-2.25 rounded-[3px] bg-tx" />
                      <span className="absolute left-[37%] right-[7%] top-9.5 h-7.5 rounded-[7px] bg-s4" />
                      <span className="absolute left-[37%] right-[7%] bottom-4 h-1.5 rounded-[3px] bg-[linear-gradient(90deg,_var(--a1),_var(--a2))]" />
                    </span>
                    <span className="flex items-center justify-between min-h-9.5 px-1.5 py-0">
                      Daylight{ton?.day ? <Icon name="check" size={17} line={2.2} /> : null}
                    </span>
                  </button>
                  <button className={tc?.black} type="button" aria-pressed={ton?.black} onClick={tgo?.black}>
                    <span
                      className="th-black block h-26 rounded-xl overflow-hidden [background:radial-gradient(120%_90%_at_90%_0%,_color-mix(in_srgb,_var(--ac)_20%,_transparent),_transparent),_var(--bg)] relative"
                      aria-hidden="true"
                    >
                      <span className="absolute left-0 top-0 bottom-0 w-[30%] bg-s2" />
                      <span className="absolute left-[6%] top-4 w-[18%] h-3 rounded-sm bg-ac" />
                      <span className="absolute left-[6%] top-9.25 w-[14%] h-1.25 rounded-[3px] bg-mid" />
                      <span className="absolute left-[6%] top-12.5 w-[16%] h-1.25 rounded-[3px] bg-mid" />
                      <span className="absolute left-[37%] top-4 w-[34%] h-2.25 rounded-[3px] bg-tx" />
                      <span className="absolute left-[37%] right-[7%] top-9.5 h-7.5 rounded-[7px] bg-s4" />
                      <span className="absolute left-[37%] right-[7%] bottom-4 h-1.5 rounded-[3px] bg-[linear-gradient(90deg,_var(--a1),_var(--a2))]" />
                    </span>
                    <span className="flex items-center justify-between min-h-9.5 px-1.5 py-0">
                      True black{ton?.black ? <Icon name="check" size={17} line={2.2} /> : null}
                    </span>
                  </button>
                  <button className={tc?.vice} type="button" aria-pressed={ton?.vice} onClick={tgo?.vice}>
                    <span
                      className="th-vice block h-26 rounded-xl overflow-hidden [background:radial-gradient(120%_90%_at_90%_0%,_color-mix(in_srgb,_var(--ac)_20%,_transparent),_transparent),_var(--bg)] relative"
                      aria-hidden="true"
                    >
                      <span className="absolute left-0 top-0 bottom-0 w-[30%] bg-s2" />
                      <span className="absolute left-[6%] top-4 w-[18%] h-3 rounded-sm bg-ac" />
                      <span className="absolute left-[6%] top-9.25 w-[14%] h-1.25 rounded-[3px] bg-mid" />
                      <span className="absolute left-[6%] top-12.5 w-[16%] h-1.25 rounded-[3px] bg-mid" />
                      <span className="absolute left-[37%] top-4 w-[34%] h-2.25 rounded-[3px] bg-tx" />
                      <span className="absolute left-[37%] right-[7%] top-9.5 h-7.5 rounded-[7px] bg-s4" />
                      <span className="absolute left-[37%] right-[7%] bottom-4 h-1.5 rounded-[3px] bg-[linear-gradient(90deg,_var(--a1),_var(--a2))]" />
                    </span>
                    <span className="flex items-center justify-between min-h-9.5 px-1.5 py-0">
                      Vice{ton?.vice ? <Icon name="check" size={17} line={2.2} /> : null}
                    </span>
                  </button>
                  <button className={tc?.sunset} type="button" aria-pressed={ton?.sunset} onClick={tgo?.sunset}>
                    <span
                      className="th-sunset block h-26 rounded-xl overflow-hidden [background:radial-gradient(120%_90%_at_90%_0%,_color-mix(in_srgb,_var(--ac)_20%,_transparent),_transparent),_var(--bg)] relative"
                      aria-hidden="true"
                    >
                      <span className="absolute left-0 top-0 bottom-0 w-[30%] bg-s2" />
                      <span className="absolute left-[6%] top-4 w-[18%] h-3 rounded-sm bg-ac" />
                      <span className="absolute left-[6%] top-9.25 w-[14%] h-1.25 rounded-[3px] bg-mid" />
                      <span className="absolute left-[6%] top-12.5 w-[16%] h-1.25 rounded-[3px] bg-mid" />
                      <span className="absolute left-[37%] top-4 w-[34%] h-2.25 rounded-[3px] bg-tx" />
                      <span className="absolute left-[37%] right-[7%] top-9.5 h-7.5 rounded-[7px] bg-s4" />
                      <span className="absolute left-[37%] right-[7%] bottom-4 h-1.5 rounded-[3px] bg-[linear-gradient(90deg,_var(--a1),_var(--a2))]" />
                    </span>
                    <span className="flex items-center justify-between min-h-9.5 px-1.5 py-0">
                      Sunset{ton?.sunset ? <Icon name="check" size={17} line={2.2} /> : null}
                    </span>
                  </button>
                  <button className={tc?.ocean} type="button" aria-pressed={ton?.ocean} onClick={tgo?.ocean}>
                    <span
                      className="th-ocean block h-26 rounded-xl overflow-hidden [background:radial-gradient(120%_90%_at_90%_0%,_color-mix(in_srgb,_var(--ac)_20%,_transparent),_transparent),_var(--bg)] relative"
                      aria-hidden="true"
                    >
                      <span className="absolute left-0 top-0 bottom-0 w-[30%] bg-s2" />
                      <span className="absolute left-[6%] top-4 w-[18%] h-3 rounded-sm bg-ac" />
                      <span className="absolute left-[6%] top-9.25 w-[14%] h-1.25 rounded-[3px] bg-mid" />
                      <span className="absolute left-[6%] top-12.5 w-[16%] h-1.25 rounded-[3px] bg-mid" />
                      <span className="absolute left-[37%] top-4 w-[34%] h-2.25 rounded-[3px] bg-tx" />
                      <span className="absolute left-[37%] right-[7%] top-9.5 h-7.5 rounded-[7px] bg-s4" />
                      <span className="absolute left-[37%] right-[7%] bottom-4 h-1.5 rounded-[3px] bg-[linear-gradient(90deg,_var(--a1),_var(--a2))]" />
                    </span>
                    <span className="flex items-center justify-between min-h-9.5 px-1.5 py-0">
                      Ocean{ton?.ocean ? <Icon name="check" size={17} line={2.2} /> : null}
                    </span>
                  </button>
                  <button className={tc?.lagoon} type="button" aria-pressed={ton?.lagoon} onClick={tgo?.lagoon}>
                    <span
                      className="th-lagoon block h-26 rounded-xl overflow-hidden [background:radial-gradient(120%_90%_at_90%_0%,_color-mix(in_srgb,_var(--ac)_20%,_transparent),_transparent),_var(--bg)] relative"
                      aria-hidden="true"
                    >
                      <span className="absolute left-0 top-0 bottom-0 w-[30%] bg-s2" />
                      <span className="absolute left-[6%] top-4 w-[18%] h-3 rounded-sm bg-ac" />
                      <span className="absolute left-[6%] top-9.25 w-[14%] h-1.25 rounded-[3px] bg-mid" />
                      <span className="absolute left-[6%] top-12.5 w-[16%] h-1.25 rounded-[3px] bg-mid" />
                      <span className="absolute left-[37%] top-4 w-[34%] h-2.25 rounded-[3px] bg-tx" />
                      <span className="absolute left-[37%] right-[7%] top-9.5 h-7.5 rounded-[7px] bg-s4" />
                      <span className="absolute left-[37%] right-[7%] bottom-4 h-1.5 rounded-[3px] bg-[linear-gradient(90deg,_var(--a1),_var(--a2))]" />
                    </span>
                    <span className="flex items-center justify-between min-h-9.5 px-1.5 py-0">
                      Lagoon{ton?.lagoon ? <Icon name="check" size={17} line={2.2} /> : null}
                    </span>
                  </button>
                  <button className={tc?.forest} type="button" aria-pressed={ton?.forest} onClick={tgo?.forest}>
                    <span
                      className="th-forest block h-26 rounded-xl overflow-hidden [background:radial-gradient(120%_90%_at_90%_0%,_color-mix(in_srgb,_var(--ac)_20%,_transparent),_transparent),_var(--bg)] relative"
                      aria-hidden="true"
                    >
                      <span className="absolute left-0 top-0 bottom-0 w-[30%] bg-s2" />
                      <span className="absolute left-[6%] top-4 w-[18%] h-3 rounded-sm bg-ac" />
                      <span className="absolute left-[6%] top-9.25 w-[14%] h-1.25 rounded-[3px] bg-mid" />
                      <span className="absolute left-[6%] top-12.5 w-[16%] h-1.25 rounded-[3px] bg-mid" />
                      <span className="absolute left-[37%] top-4 w-[34%] h-2.25 rounded-[3px] bg-tx" />
                      <span className="absolute left-[37%] right-[7%] top-9.5 h-7.5 rounded-[7px] bg-s4" />
                      <span className="absolute left-[37%] right-[7%] bottom-4 h-1.5 rounded-[3px] bg-[linear-gradient(90deg,_var(--a1),_var(--a2))]" />
                    </span>
                    <span className="flex items-center justify-between min-h-9.5 px-1.5 py-0">
                      Forest{ton?.forest ? <Icon name="check" size={17} line={2.2} /> : null}
                    </span>
                  </button>
                  <button className={tc?.crimson} type="button" aria-pressed={ton?.crimson} onClick={tgo?.crimson}>
                    <span
                      className="th-crimson block h-26 rounded-xl overflow-hidden [background:radial-gradient(120%_90%_at_90%_0%,_color-mix(in_srgb,_var(--ac)_20%,_transparent),_transparent),_var(--bg)] relative"
                      aria-hidden="true"
                    >
                      <span className="absolute left-0 top-0 bottom-0 w-[30%] bg-s2" />
                      <span className="absolute left-[6%] top-4 w-[18%] h-3 rounded-sm bg-ac" />
                      <span className="absolute left-[6%] top-9.25 w-[14%] h-1.25 rounded-[3px] bg-mid" />
                      <span className="absolute left-[6%] top-12.5 w-[16%] h-1.25 rounded-[3px] bg-mid" />
                      <span className="absolute left-[37%] top-4 w-[34%] h-2.25 rounded-[3px] bg-tx" />
                      <span className="absolute left-[37%] right-[7%] top-9.5 h-7.5 rounded-[7px] bg-s4" />
                      <span className="absolute left-[37%] right-[7%] bottom-4 h-1.5 rounded-[3px] bg-[linear-gradient(90deg,_var(--a1),_var(--a2))]" />
                    </span>
                    <span className="flex items-center justify-between min-h-9.5 px-1.5 py-0">
                      Crimson{ton?.crimson ? <Icon name="check" size={17} line={2.2} /> : null}
                    </span>
                  </button>
                  <button className={tc?.lavender} type="button" aria-pressed={ton?.lavender} onClick={tgo?.lavender}>
                    <span
                      className="th-lavender block h-26 rounded-xl overflow-hidden [background:radial-gradient(120%_90%_at_90%_0%,_color-mix(in_srgb,_var(--ac)_20%,_transparent),_transparent),_var(--bg)] relative"
                      aria-hidden="true"
                    >
                      <span className="absolute left-0 top-0 bottom-0 w-[30%] bg-s2" />
                      <span className="absolute left-[6%] top-4 w-[18%] h-3 rounded-sm bg-ac" />
                      <span className="absolute left-[6%] top-9.25 w-[14%] h-1.25 rounded-[3px] bg-mid" />
                      <span className="absolute left-[6%] top-12.5 w-[16%] h-1.25 rounded-[3px] bg-mid" />
                      <span className="absolute left-[37%] top-4 w-[34%] h-2.25 rounded-[3px] bg-tx" />
                      <span className="absolute left-[37%] right-[7%] top-9.5 h-7.5 rounded-[7px] bg-s4" />
                      <span className="absolute left-[37%] right-[7%] bottom-4 h-1.5 rounded-[3px] bg-[linear-gradient(90deg,_var(--a1),_var(--a2))]" />
                    </span>
                    <span className="flex items-center justify-between min-h-9.5 px-1.5 py-0">
                      Lavender{ton?.lavender ? <Icon name="check" size={17} line={2.2} /> : null}
                    </span>
                  </button>
                  <button className={tc?.gold} type="button" aria-pressed={ton?.gold} onClick={tgo?.gold}>
                    <span
                      className="th-gold block h-26 rounded-xl overflow-hidden [background:radial-gradient(120%_90%_at_90%_0%,_color-mix(in_srgb,_var(--ac)_20%,_transparent),_transparent),_var(--bg)] relative"
                      aria-hidden="true"
                    >
                      <span className="absolute left-0 top-0 bottom-0 w-[30%] bg-s2" />
                      <span className="absolute left-[6%] top-4 w-[18%] h-3 rounded-sm bg-ac" />
                      <span className="absolute left-[6%] top-9.25 w-[14%] h-1.25 rounded-[3px] bg-mid" />
                      <span className="absolute left-[6%] top-12.5 w-[16%] h-1.25 rounded-[3px] bg-mid" />
                      <span className="absolute left-[37%] top-4 w-[34%] h-2.25 rounded-[3px] bg-tx" />
                      <span className="absolute left-[37%] right-[7%] top-9.5 h-7.5 rounded-[7px] bg-s4" />
                      <span className="absolute left-[37%] right-[7%] bottom-4 h-1.5 rounded-[3px] bg-[linear-gradient(90deg,_var(--a1),_var(--a2))]" />
                    </span>
                    <span className="flex items-center justify-between min-h-9.5 px-1.5 py-0">
                      Gold{ton?.gold ? <Icon name="check" size={17} line={2.2} /> : null}
                    </span>
                  </button>
                  <button className={tc?.slate} type="button" aria-pressed={ton?.slate} onClick={tgo?.slate}>
                    <span
                      className="th-slate block h-26 rounded-xl overflow-hidden [background:radial-gradient(120%_90%_at_90%_0%,_color-mix(in_srgb,_var(--ac)_20%,_transparent),_transparent),_var(--bg)] relative"
                      aria-hidden="true"
                    >
                      <span className="absolute left-0 top-0 bottom-0 w-[30%] bg-s2" />
                      <span className="absolute left-[6%] top-4 w-[18%] h-3 rounded-sm bg-ac" />
                      <span className="absolute left-[6%] top-9.25 w-[14%] h-1.25 rounded-[3px] bg-mid" />
                      <span className="absolute left-[6%] top-12.5 w-[16%] h-1.25 rounded-[3px] bg-mid" />
                      <span className="absolute left-[37%] top-4 w-[34%] h-2.25 rounded-[3px] bg-tx" />
                      <span className="absolute left-[37%] right-[7%] top-9.5 h-7.5 rounded-[7px] bg-s4" />
                      <span className="absolute left-[37%] right-[7%] bottom-4 h-1.5 rounded-[3px] bg-[linear-gradient(90deg,_var(--a1),_var(--a2))]" />
                    </span>
                    <span className="flex items-center justify-between min-h-9.5 px-1.5 py-0">
                      Slate{ton?.slate ? <Icon name="check" size={17} line={2.2} /> : null}
                    </span>
                  </button>
                  <button className={tc?.custom} type="button" aria-pressed={ton?.custom} onClick={tgo?.custom}>
                    <span
                      className="th-custom block h-26 rounded-xl overflow-hidden [background:radial-gradient(120%_90%_at_90%_0%,_color-mix(in_srgb,_var(--ac)_20%,_transparent),_transparent),_var(--bg)] relative"
                      aria-hidden="true"
                    >
                      <span className="absolute left-0 top-0 bottom-0 w-[30%] bg-s2" />
                      <span className="absolute left-[6%] top-4 w-[18%] h-3 rounded-sm bg-ac" />
                      <span className="absolute left-[6%] top-9.25 w-[14%] h-1.25 rounded-[3px] bg-mid" />
                      <span className="absolute left-[6%] top-12.5 w-[16%] h-1.25 rounded-[3px] bg-mid" />
                      <span className="absolute left-[37%] top-4 w-[34%] h-2.25 rounded-[3px] bg-tx" />
                      <span className="absolute left-[37%] right-[7%] top-9.5 h-7.5 rounded-[7px] bg-s4" />
                      <span className="absolute left-[37%] right-[7%] bottom-4 h-1.5 rounded-[3px] bg-[linear-gradient(90deg,_var(--a1),_var(--a2))]" />
                    </span>
                    <span className="flex items-center justify-between min-h-9.5 px-1.5 py-0">
                      Your colour{ton?.custom ? <Icon name="check" size={17} line={2.2} /> : null}
                    </span>
                  </button>
                </div>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Your colour</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">Pick any colour to build your own theme</div>
                  </div>
                  <label className="relative flex items-center gap-2.5 h-10 p-0 pr-3.5 pl-2 rounded-[10px] bg-s4 cursor-pointer">
                    <input
                      className="w-6.5 h-6.5 p-0 border-0 rounded-[7px] bg-transparent"
                      type="color"
                      aria-label="Your colour"
                      value={accent}
                      onChange={onAccent}
                    />
                    <span className="mono text-[13px]">{accent}</span>
                  </label>
                </div>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Soft gradients</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">Faded light behind the app and on cards</div>
                  </div>
                  <button
                    className={o?.glow?.c}
                    type="button"
                    role="switch"
                    aria-label="Soft gradients"
                    aria-checked={o?.glow?.on}
                    onClick={o?.glow?.go}
                  >
                    <span />
                  </button>
                </div>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">List size</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">Compact fits more mods on screen</div>
                  </div>
                  <div className="flex flex-wrap gap-1.5">
                    {(g?.size || []).map((c: any, i: number) => (
                      <button key={keyOf(c, i)} className={c.c} type="button" aria-pressed={c.on} onClick={c.go}>
                        {c.t}
                      </button>
                    ))}
                  </div>
                </div>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Text size</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">Makes the whole app smaller or larger</div>
                  </div>
                  <div className="flex flex-wrap gap-1.5">
                    {(g?.text || []).map((c: any, i: number) => (
                      <button key={keyOf(c, i)} className={c.c} type="button" aria-pressed={c.on} onClick={c.go}>
                        {c.t}
                      </button>
                    ))}
                  </div>
                </div>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Show cover art</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">Pictures next to each mod</div>
                  </div>
                  <button
                    className={o?.art?.c}
                    type="button"
                    role="switch"
                    aria-label="Show cover art"
                    aria-checked={o?.art?.on}
                    onClick={o?.art?.go}
                  >
                    <span />
                  </button>
                </div>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Smooth scrolling</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">Lists glide to a stop</div>
                  </div>
                  <button
                    className={o?.smooth?.c}
                    type="button"
                    role="switch"
                    aria-label="Smooth scrolling"
                    aria-checked={o?.smooth?.on}
                    onClick={o?.smooth?.go}
                  >
                    <span />
                  </button>
                </div>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Reduce motion</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">Turns off most animations</div>
                  </div>
                  <button
                    className={o?.mot?.c}
                    type="button"
                    role="switch"
                    aria-label="Reduce motion"
                    aria-checked={o?.mot?.on}
                    onClick={o?.mot?.go}
                  >
                    <span />
                  </button>
                </div>
              </div>
            ) : null}
            {is?.Language ? (
              <div data-fade="Language">
                <h2 className="m-0 font-semibold tracking-[-0.02em] text-[22px] mb-2.5">Language</h2>
                <p className="mx-0 mt-0 mb-4.5 text-mid leading-[1.5]">Choose the language Nyxara uses. It changes straight away.</p>
                <div className="grid grid-cols-[repeat(auto-fill,minmax(212px,1fr))] gap-2.5" data-nt="1">
                  {(langs || []).map((l: any, i: number) => (
                    <button key={keyOf(l, i)} className={l.c} type="button" aria-pressed={l.on} lang={l.code} onClick={l.go}>
                      <span className="flex-1 min-w-0">
                        <span className="block text-[15px] font-semibold" data-nt="1">
                          {l.n}
                        </span>
                        <span className="block mt-0.75 text-[13px] text-mid" lang="en">
                          {l.e}
                        </span>
                      </span>
                      {l.on ? <Icon name="check" size={18} line={2.2} /> : null}
                    </button>
                  ))}
                </div>
                <div className="mt-5">
                  <button
                    className="hb h-11 px-4 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
                    type="button"
                    onClick={sysLang}
                  >
                    <Icon name="monitor" size={17} line={1.75} />
                    Use my system language
                  </button>
                </div>
              </div>
            ) : null}
            {is?.Game_folders ? (
              <div data-fade="Game folders">
                <h2 className="m-0 font-semibold tracking-[-0.02em] text-[22px] mb-2.5">Game folders</h2>
                <div className="flex flex-wrap items-center gap-3 mb-2">
                  <p className="flex-[1_1_260px] m-0 text-mid leading-[1.5]">
                    Where your game is, where Nyxara puts your mods, and what starts the game.
                  </p>
                  <a
                    className="hb lt h-10.5 px-4 py-0 border-0 rounded-[10px] bg-prim text-on text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
                    href="#folders"
                  >
                    <Icon name="pencil" size={17} line={1.75} />
                    Edit folders
                  </a>
                </div>
                <div className="flex items-start gap-4 px-0 py-4.5 border-b border-b-s4">
                  <span
                    className="w-11.5 h-11.5 flex-none grid place-items-center rounded-xl bg-s4 text-[18px] font-semibold"
                    aria-hidden="true"
                  >
                    M
                  </span>
                  <div className="flex-1 min-w-0">
                    <div className="font-medium">Mods folder</div>
                    <div className="text-mid mt-1 [font:400_13px/1.5_var(--mo)] wrap-anywhere">{fo?.m?.p}</div>
                    <div className="flex flex-wrap gap-1.5 mt-2.25">
                      {(fo?.m?.t || []).map((t: any, i: number) => (
                        <span key={keyOf(t, i)} className={t.c}>
                          {t.t}
                        </span>
                      ))}
                    </div>
                  </div>
                </div>
                <div className="flex items-start gap-4 px-0 py-4.5 border-b border-b-s4">
                  <span
                    className="w-11.5 h-11.5 flex-none grid place-items-center rounded-xl bg-s4 text-[18px] font-semibold"
                    aria-hidden="true"
                  >
                    G
                  </span>
                  <div className="flex-1 min-w-0">
                    <div className="font-medium">Game folder</div>
                    <div className="text-mid mt-1 [font:400_13px/1.5_var(--mo)] wrap-anywhere">{fo?.g?.p}</div>
                    <div className="flex flex-wrap gap-1.5 mt-2.25">
                      {(fo?.g?.t || []).map((t: any, i: number) => (
                        <span key={keyOf(t, i)} className={t.c}>
                          {t.t}
                        </span>
                      ))}
                    </div>
                  </div>
                </div>
                <div className="flex items-start gap-4 px-0 py-4.5 border-b border-b-s4">
                  <span
                    className="w-11.5 h-11.5 flex-none grid place-items-center rounded-xl bg-s4 text-[18px] font-semibold"
                    aria-hidden="true"
                  >
                    L
                  </span>
                  <div className="flex-1 min-w-0">
                    <div className="font-medium">Launcher folder</div>
                    <div className="text-mid mt-1 [font:400_13px/1.5_var(--mo)] wrap-anywhere">{fo?.l?.p}</div>
                    <div className="flex flex-wrap gap-1.5 mt-2.25">
                      {(fo?.l?.t || []).map((t: any, i: number) => (
                        <span key={keyOf(t, i)} className={t.c}>
                          {t.t}
                        </span>
                      ))}
                    </div>
                  </div>
                </div>
              </div>
            ) : null}
            {is?.Performance ? (
              <div data-fade="Performance">
                <h2 className="m-0 font-semibold tracking-[-0.02em] text-[22px] mb-2.5">Performance</h2>
                <section className="mx-0 mt-2 mb-2.5 px-5.5 py-5 rounded-[18px] bg-card" aria-label="Your PC">
                  <h3 className="mx-0 mt-0 mb-4 text-[15px] font-semibold">Your PC</h3>
                  <div className="grid grid-cols-[repeat(auto-fit,minmax(240px,1fr))] gap-x-6 gap-y-4">
                    {(pc || []).map((r: any, i: number) => (
                      <div key={keyOf(r, i)} className="min-w-0">
                        <div className="text-[13px] text-mid">{r.n}</div>
                        <div className="mt-0.75 font-medium leading-[1.35] wrap-anywhere">{r.w}</div>
                      </div>
                    ))}
                  </div>
                </section>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Hardware acceleration</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">Uses your graphics card to draw the app</div>
                  </div>
                  <button
                    className={o?.hw?.c}
                    type="button"
                    role="switch"
                    aria-label="Hardware acceleration"
                    aria-checked={o?.hw?.on}
                    onClick={o?.hw?.go}
                  >
                    <span />
                  </button>
                </div>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Processor threads</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">Used for scanning archives and checking conflicts</div>
                  </div>
                  <div className="flex flex-wrap gap-1.5">
                    {(g?.thr || []).map((c: any, i: number) => (
                      <button key={keyOf(c, i)} className={c.c} type="button" aria-pressed={c.on} onClick={c.go}>
                        {c.t}
                      </button>
                    ))}
                  </div>
                </div>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Memory for indexing</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">More makes big archives faster to search</div>
                  </div>
                  <div className="flex flex-wrap gap-1.5">
                    {(g?.mem || []).map((c: any, i: number) => (
                      <button key={keyOf(c, i)} className={c.c} type="button" aria-pressed={c.on} onClick={c.go}>
                        {c.t}
                      </button>
                    ))}
                  </div>
                </div>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Preview quality</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">For textures and models in the RPF Manager</div>
                  </div>
                  <div className="flex flex-wrap gap-1.5">
                    {(g?.tex || []).map((c: any, i: number) => (
                      <button key={keyOf(c, i)} className={c.c} type="button" aria-pressed={c.on} onClick={c.go}>
                        {c.t}
                      </button>
                    ))}
                  </div>
                </div>
              </div>
            ) : null}
            {is?.Mods ? (
              <div data-fade="Mods">
                <h2 className="m-0 font-semibold tracking-[-0.02em] text-[22px] mb-2.5">Mods</h2>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Put new mods into the game straight away</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">Otherwise they wait until you press Deploy</div>
                  </div>
                  <button
                    className={o?.auto?.c}
                    type="button"
                    role="switch"
                    aria-label="Put new mods into the game straight away"
                    aria-checked={o?.auto?.on}
                    onClick={o?.auto?.go}
                  >
                    <span />
                  </button>
                </div>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Check new mods for conflicts</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">Looks for files that two mods both change</div>
                  </div>
                  <button
                    className={o?.chk?.c}
                    type="button"
                    role="switch"
                    aria-label="Check new mods for conflicts"
                    aria-checked={o?.chk?.on}
                    onClick={o?.chk?.go}
                  >
                    <span />
                  </button>
                </div>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Sort new mods automatically</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">Puts each one where it works best</div>
                  </div>
                  <button
                    className={o?.sort?.c}
                    type="button"
                    role="switch"
                    aria-label="Sort new mods automatically"
                    aria-checked={o?.sort?.on}
                    onClick={o?.sort?.go}
                  >
                    <span />
                  </button>
                </div>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Update mods</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">Choose how updates are handled</div>
                  </div>
                  <div className="flex flex-wrap gap-1.5">
                    {(g?.upd || []).map((c: any, i: number) => (
                      <button key={keyOf(c, i)} className={c.c} type="button" aria-pressed={c.on} onClick={c.go}>
                        {c.t}
                      </button>
                    ))}
                  </div>
                </div>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Save games for each profile</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">Every profile gets its own saves</div>
                  </div>
                  <button
                    className={o?.saves?.c}
                    type="button"
                    role="switch"
                    aria-label="Save games for each profile"
                    aria-checked={o?.saves?.on}
                    onClick={o?.saves?.go}
                  >
                    <span />
                  </button>
                </div>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Where your mods are kept</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">{lib}</div>
                  </div>
                  <button
                    className="hb h-10 px-4.5 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
                    type="button"
                    onClick={mvLib}
                  >
                    Move
                  </button>
                </div>
              </div>
            ) : null}
            {is?.Game ? (
              <div data-fade="Game">
                <h2 className="m-0 font-semibold tracking-[-0.02em] text-[22px] mb-2.5">Game</h2>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Run in a window</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">The game does not fill the screen</div>
                  </div>
                  <button
                    className={o?.windowed?.c}
                    type="button"
                    role="switch"
                    aria-label="Run in a window"
                    aria-checked={o?.windowed?.on}
                    onClick={o?.windowed?.go}
                  >
                    <span />
                  </button>
                </div>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Start without BattlEye</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">For single-player mods that need it</div>
                  </div>
                  <button
                    className={o?.eye?.c}
                    type="button"
                    role="switch"
                    aria-label="Start without BattlEye"
                    aria-checked={o?.eye?.on}
                    onClick={o?.eye?.go}
                  >
                    <span />
                  </button>
                </div>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Borderless window</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">Makes switching apps easier</div>
                  </div>
                  <button
                    className={o?.border?.c}
                    type="button"
                    role="switch"
                    aria-label="Borderless window"
                    aria-checked={o?.border?.on}
                    onClick={o?.border?.go}
                  >
                    <span />
                  </button>
                </div>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Close Nyxara after launch</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">It goes to the tray and stays ready</div>
                  </div>
                  <button
                    className={o?.close?.c}
                    type="button"
                    role="switch"
                    aria-label="Close Nyxara after launch"
                    aria-checked={o?.close?.on}
                    onClick={o?.close?.go}
                  >
                    <span />
                  </button>
                </div>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Put mods away after playing</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">Takes them out of the game when you close it</div>
                  </div>
                  <button
                    className={o?.away?.c}
                    type="button"
                    role="switch"
                    aria-label="Put mods away after playing"
                    aria-checked={o?.away?.on}
                    onClick={o?.away?.go}
                  >
                    <span />
                  </button>
                </div>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Hold scripts back after a game update</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">Until you mark them as working</div>
                  </div>
                  <button
                    className={o?.hold?.c}
                    type="button"
                    role="switch"
                    aria-label="Hold scripts back after a game update"
                    aria-checked={o?.hold?.on}
                    onClick={o?.hold?.go}
                  >
                    <span />
                  </button>
                </div>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Console type</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">Which Xbox your launcher acts as</div>
                  </div>
                  <div className="flex flex-wrap gap-1.5">
                    {(g?.console || []).map((c: any, i: number) => (
                      <button key={keyOf(c, i)} className={c.c} type="button" aria-pressed={c.on} onClick={c.go}>
                        {c.t}
                      </button>
                    ))}
                  </div>
                </div>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Game versions to keep</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">Copies of the game program, made before it changes</div>
                  </div>
                  <div className="flex flex-wrap gap-1.5">
                    {(g?.keep || []).map((c: any, i: number) => (
                      <button key={keyOf(c, i)} className={c.c} type="button" aria-pressed={c.on} onClick={c.go}>
                        {c.t}
                      </button>
                    ))}
                  </div>
                </div>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Game folder</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">
                      <span className="wrap-anywhere">{gdir}</span>
                    </div>
                  </div>
                  <a
                    className="hb h-10 px-4.5 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
                    href="#game"
                  >
                    Open game page
                  </a>
                </div>
              </div>
            ) : null}
            {is?.Downloads ? (
              <div data-fade="Downloads">
                <h2 className="m-0 font-semibold tracking-[-0.02em] text-[22px] mb-2.5">Downloads</h2>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Downloads at once</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">More can slow down other things on your network</div>
                  </div>
                  <div className="flex flex-wrap gap-1.5">
                    {(g?.dls || []).map((c: any, i: number) => (
                      <button key={keyOf(c, i)} className={c.c} type="button" aria-pressed={c.on} onClick={c.go}>
                        {c.t}
                      </button>
                    ))}
                  </div>
                </div>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Speed limit</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">Leaves room for everyone else</div>
                  </div>
                  <div className="flex flex-wrap gap-1.5">
                    {(g?.cap || []).map((c: any, i: number) => (
                      <button key={keyOf(c, i)} className={c.c} type="button" aria-pressed={c.on} onClick={c.go}>
                        {c.t}
                      </button>
                    ))}
                  </div>
                </div>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Keep downloaded files</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">Lets you reinstall a mod without the internet</div>
                  </div>
                  <button
                    className={o?.arch?.c}
                    type="button"
                    role="switch"
                    aria-label="Keep downloaded files"
                    aria-checked={o?.arch?.on}
                    onClick={o?.arch?.go}
                  >
                    <span />
                  </button>
                </div>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Where your browser saves files</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">{dldir}</div>
                  </div>
                  <button
                    className="hb h-10 px-4.5 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
                    type="button"
                    onClick={chDl}
                  >
                    Change
                  </button>
                </div>
              </div>
            ) : null}
            {is?.Notifications ? (
              <div data-fade="Notifications">
                <h2 className="m-0 font-semibold tracking-[-0.02em] text-[22px] mb-2.5">Notifications</h2>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Show notifications</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">Warnings and anything you can undo always show</div>
                  </div>
                  <button
                    className={o?.pop?.c}
                    type="button"
                    role="switch"
                    aria-label="Show notifications"
                    aria-checked={o?.pop?.on}
                    onClick={o?.pop?.go}
                  >
                    <span />
                  </button>
                </div>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Position</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">Where they appear</div>
                  </div>
                  <div className="flex flex-wrap gap-1.5">
                    {(g?.tpos || []).map((c: any, i: number) => (
                      <button key={keyOf(c, i)} className={c.c} type="button" aria-pressed={c.on} onClick={c.go}>
                        {c.t}
                      </button>
                    ))}
                  </div>
                </div>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">How long they stay</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">Hold the pointer over one to keep it open</div>
                  </div>
                  <div className="flex flex-wrap gap-1.5">
                    {(g?.tlen || []).map((c: any, i: number) => (
                      <button key={keyOf(c, i)} className={c.c} type="button" aria-pressed={c.on} onClick={c.go}>
                        {c.t}
                      </button>
                    ))}
                  </div>
                </div>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Play a sound</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">A quiet tick when something finishes</div>
                  </div>
                  <button
                    className={o?.snd?.c}
                    type="button"
                    role="switch"
                    aria-label="Play a sound"
                    aria-checked={o?.snd?.on}
                    onClick={o?.snd?.go}
                  >
                    <span />
                  </button>
                </div>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Test</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">See how they look</div>
                  </div>
                  <button
                    className="hb h-10 px-4.5 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
                    type="button"
                    onClick={test}
                  >
                    Show one
                  </button>
                </div>
              </div>
            ) : null}
            {is?.Privacy ? (
              <div data-fade="Privacy">
                <h2 className="m-0 font-semibold tracking-[-0.02em] text-[22px] mb-2.5">Privacy</h2>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Crash reports stay on this PC</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">Nyxara never sends them. You choose who gets one.</div>
                  </div>
                  <button
                    className="hb h-10 px-4.5 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
                    type="button"
                    onClick={repDir}
                  >
                    Open folder
                  </button>
                </div>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Nothing is counted</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">
                      Nyxara does not track what you do. It only contacts GitHub and the mod sites.
                    </div>
                  </div>
                  <button
                    className="hb h-10 px-4.5 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
                    type="button"
                    onClick={dataDir}
                  >
                    Open data folder
                  </button>
                </div>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Show my name on shared profiles</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">Friends see who made the code</div>
                  </div>
                  <button
                    className={o?.name?.c}
                    type="button"
                    role="switch"
                    aria-label="Show my name on shared profiles"
                    aria-checked={o?.name?.on}
                    onClick={o?.name?.go}
                  >
                    <span />
                  </button>
                </div>
              </div>
            ) : null}
            {is?.Shortcuts ? (
              <div data-fade="Shortcuts">
                <h2 className="m-0 font-semibold tracking-[-0.02em] text-[22px] mb-2.5">Shortcuts</h2>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Search your mods</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">Jumps to the search box</div>
                  </div>
                  <span className="flex gap-1.25">
                    <kbd className="[font-family:inherit] text-[13px] font-medium min-w-7.5 h-7.5 box-border px-2.5 py-0 rounded-lg bg-s4 grid place-items-center">
                      Ctrl
                    </kbd>
                    <kbd className="[font-family:inherit] text-[13px] font-medium min-w-7.5 h-7.5 box-border px-2.5 py-0 rounded-lg bg-s4 grid place-items-center">
                      F
                    </kbd>
                  </span>
                </div>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Turn a mod on or off</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">Works on the selected mod</div>
                  </div>
                  <span className="flex gap-1.25">
                    <kbd className="[font-family:inherit] text-[13px] font-medium min-w-7.5 h-7.5 box-border px-2.5 py-0 rounded-lg bg-s4 grid place-items-center">
                      Space
                    </kbd>
                  </span>
                </div>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Move a mod</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">Focus its handle first</div>
                  </div>
                  <span className="flex gap-1.25">
                    <kbd className="[font-family:inherit] text-[13px] font-medium min-w-7.5 h-7.5 box-border px-2.5 py-0 rounded-lg bg-s4 grid place-items-center">
                      Up
                    </kbd>
                    <kbd className="[font-family:inherit] text-[13px] font-medium min-w-7.5 h-7.5 box-border px-2.5 py-0 rounded-lg bg-s4 grid place-items-center">
                      Down
                    </kbd>
                  </span>
                </div>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Close a window or menu</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">Works everywhere</div>
                  </div>
                  <span className="flex gap-1.25">
                    <kbd className="[font-family:inherit] text-[13px] font-medium min-w-7.5 h-7.5 box-border px-2.5 py-0 rounded-lg bg-s4 grid place-items-center">
                      Esc
                    </kbd>
                  </span>
                </div>
              </div>
            ) : null}
            {is?.Updates ? (
              <div data-fade="Updates">
                <h2 className="m-0 font-semibold tracking-[-0.02em] text-[22px] mb-2.5">Updates</h2>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">{str`Nyxara ${k.ver}`}</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">{upx}</div>
                  </div>
                  <button
                    className="hb h-10 px-4 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
                    type="button"
                    onClick={chk}
                  >
                    <Icon name="rotate-ccw" size={17} line={1.75} />
                    Check for updates
                  </button>
                </div>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Version type</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">Preview gets new features early, with more bugs</div>
                  </div>
                  <div className="flex flex-wrap gap-1.5">
                    {(g?.chan || []).map((c: any, i: number) => (
                      <button key={keyOf(c, i)} className={c.c} type="button" aria-pressed={c.on} onClick={c.go}>
                        {c.t}
                      </button>
                    ))}
                  </div>
                </div>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Releases on GitHub</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">Every version with its notes and files</div>
                  </div>
                  <a
                    className="hb h-10 px-4.5 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
                    href="#github"
                  >
                    Open GitHub
                  </a>
                </div>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Other versions</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">Go back to an earlier version of Nyxara</div>
                  </div>
                  <button
                    className="hb h-10 px-4.5 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
                    type="button"
                    onClick={vers}
                  >
                    Show all
                  </button>
                </div>
              </div>
            ) : null}
            {is?.About ? (
              <div data-fade="About">
                <div className="flex items-center gap-4.5 pb-3">
                  <img className="block w-19 h-19 flex-none" src="assets/logo.png" alt="Nyxara logo" width="76" height="76" />
                  <div>
                    <h2 className="m-0 font-semibold tracking-[-0.02em] text-[26px]">Nyxara</h2>
                    <div className="mt-1.25 text-mid">{str`${k.ver}, ${k.build}`}</div>
                    <div className="mt-1.25 text-mid">
                      {'Created by '}
                      <span className="text-tx font-semibold">Aciseus</span>
                    </div>
                  </div>
                </div>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Disclaimer</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">Nyxara is not connected to Rockstar Games or Take-Two Interactive</div>
                  </div>
                  <a
                    className="hb h-10 px-4.5 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
                    href="#welcome"
                  >
                    Read it
                  </a>
                </div>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Licence</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">
                      Proprietary. You can contribute to the official repository, but not sell or redistribute the code.
                    </div>
                  </div>
                  <button
                    className="hb h-10 px-4.5 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
                    type="button"
                    onClick={lic}
                  >
                    View
                  </button>
                </div>
                <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
                  <div className="flex-[1_1_220px]">
                    <div className="font-medium">Community</div>
                    <div className="text-mid mt-0.75 leading-[1.45]">Get help and follow development</div>
                  </div>
                  <div className="flex gap-2 w-59">
                    <a className="so dc no-underline" href="#discord">
                      <img className="w-5.25 h-4 flex-none [filter:brightness(0)_invert(1)]" src="assets/discord.png" alt="" />
                      Discord
                    </a>
                    <a className="so gh no-underline" href="#github">
                      <img className="w-4.5 h-4.5 flex-none [filter:brightness(0)_invert(1)]" src="assets/github.png" alt="" />
                      GitHub
                    </a>
                  </div>
                </div>
              </div>
            ) : null}
            {miss ? (
              <p className="px-0 py-10 text-mid" data-fade="1">
                No setting matches. Try another word.
              </p>
            ) : null}
          </div>
        </main>
      </div>
      <footer className="flex flex-wrap justify-between gap-x-4 gap-y-1 px-7 py-3 text-[13px] text-mid flex-none">
        <span>Changes save as you make them</span>
        <span>{k.build}</span>
      </footer>
    </div>
  );
}
