import { Icon } from '../components/Icon';
import { WindowButtons } from '../components/WindowButtons';
import { keyOf } from '../lib/nx';
import { at } from '../lib/api';
import type { Shown } from '../lib/page';

/* The game and its saved copies. */
export function Game({
  v: { backs, bk, cclr, chas, chdir, cx, dir, foot, fslow, fsok, fsx, hand, hero, hlook, hno, k, lgo, ln, ms, nob, o, v, ver },
}: Shown) {
  return (
    <div className="pg flex-[999_1_600px] min-w-0 min-h-0 max-h-full flex flex-col">
      <WindowButtons k={k} />
      <header className="flex flex-wrap items-center gap-2.5 px-7 pt-1 pb-4.5 flex-none">
        <div className="flex-[1_1_200px]">
          <h1 className="m-0 text-[28px] font-semibold tracking-[-0.03em]">Game</h1>
        </div>
        <button
          className="hb h-11 px-4 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
          type="button"
          onClick={k.gdir}
        >
          <Icon name="folder" size={17} />
          Open folder
        </button>
        <button
          className="hb lt h-11 px-4 py-0 border-0 rounded-[10px] bg-prim text-on text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
          type="button"
          onClick={k.play}
        >
          <Icon name="play" size={17} />
          {k.playText}
        </button>
      </header>
      <main className="sc flex-1 min-h-0 px-7 pt-0 pb-5 flex flex-col gap-4">
        <section className="relative min-h-75 flex-none rounded-[20px] overflow-hidden bg-s5">
          <img className="absolute inset-0 w-full h-full object-cover [object-position:50%_24%]" src={at(hero)} alt="" />
          <div
            className="absolute inset-0 bg-[linear-gradient(90deg,_rgba(14,8,18,.86),_rgba(14,8,18,.55)_34%,_transparent_60%)]"
            aria-hidden="true"
          />
          <div className="relative px-8 py-7.5 max-w-115 text-[#FFF]">
            <h2 className="m-0 text-[34px] font-semibold tracking-[-0.04em]">Grand Theft Auto VI</h2>
            <p className="mx-0 mt-2.5 mb-5.5 text-[#ECECEC] leading-[1.6]">
              {ver}
              <br />
              <span className="mono text-[13px] wrap-anywhere">{dir}</span>
            </p>
            <button
              className="hb h-11 px-4.5 py-0 border-0 rounded-[10px] text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border bg-bg"
              type="button"
              onClick={chdir}
            >
              Change folder
            </button>
          </div>
        </section>
        <div className="cols flex flex-wrap gap-4 items-stretch">
          <section className="rounded-[18px] bg-card px-5.5 py-5 box-border flex-[1_1_420px] min-w-0">
            <h2 className="m-0 text-[17px] font-semibold tracking-[-0.02em]">Health</h2>
            <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
              <div className="flex-[1_1_220px]">
                <div className="font-medium">Game files</div>
                <div className="text-mid mt-0.75 leading-[1.45]">{v?.x}</div>
              </div>
              <button
                className="hb h-10 px-4.5 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border min-w-28"
                type="button"
                onClick={v?.go}
                disabled={v?.busy}
              >
                {v?.l}
              </button>
            </div>
            <div
              className="h-1 -mt-0.25 rounded-xs overflow-hidden"
              role="progressbar"
              aria-label="File check"
              aria-valuemin={0}
              aria-valuemax={100}
              aria-valuenow={v?.p}
            >
              <div
                className="h-1 bg-[linear-gradient(90deg,_var(--a1),_var(--a2))] [transition:width_.2s_linear]"
                style={{ width: v?.w }}
              />
            </div>
            <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
              <div className="flex-[1_1_220px]">
                <div className="font-medium">Launcher</div>
                <div className="text-mid mt-0.75 leading-[1.45]">{ln}</div>
              </div>
              <button
                className="hb h-10 px-4.5 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border min-w-28"
                type="button"
                onClick={lgo}
              >
                Change
              </button>
            </div>
            <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
              <div className="flex-[1_1_220px]">
                <div className="font-medium">Mod support</div>
                <div className="text-mid mt-0.75 leading-[1.45]">{ms?.x}</div>
              </div>
              {ms?.ok ? <Icon name="check" size={20} line={2} /> : null}
              {ms?.no ? (
                <button
                  className="hb h-10 px-4.5 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border min-w-28"
                  type="button"
                  onClick={ms?.go}
                >
                  {ms?.l}
                </button>
              ) : null}
            </div>
            <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
              <div className="flex-[1_1_220px]">
                <div className="font-medium">Free space</div>
                <div className="text-mid mt-0.75 leading-[1.45]">{fsx}</div>
              </div>
              {fsok ? <Icon name="check" size={20} line={2} /> : null}
              {fslow ? <Icon name="alert" size={16} /> : null}
            </div>
            <div className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
              <div className="flex-[1_1_220px]">
                <div className="font-medium">Launcher cache</div>
                <div className="text-mid mt-0.75 leading-[1.45]">{cx}</div>
              </div>
              {chas ? (
                <button
                  className="hb h-10 px-4.5 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border min-w-28"
                  type="button"
                  onClick={cclr}
                >
                  Clear
                </button>
              ) : null}
            </div>
          </section>
          <section className="rounded-[18px] bg-card px-5.5 py-5 box-border flex-[1_1_420px] min-w-0">
            <h2 className="m-0 text-[17px] font-semibold tracking-[-0.02em]">When the game starts</h2>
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
          </section>
        </div>
        <section className="rounded-[18px] bg-card px-5.5 py-5 box-border">
          <div className="flex items-center gap-3">
            <div className="flex-1">
              <h2 className="m-0 text-[17px] font-semibold tracking-[-0.02em]">Files added by hand</h2>
            </div>
            <button
              className="hb h-10 px-4 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
              type="button"
              onClick={hlook}
            >
              <Icon name="plus" size={17} />
              Look again
            </button>
          </div>
          {hno ? (
            <p className="mx-0 mt-3.5 mb-1 text-mid leading-[1.5]">
              Every file in your game and mods folder is either the game’s own or was put there by Nyxara.
            </p>
          ) : null}
          {(hand || []).map((h: any, i: number) => (
            <div key={keyOf(h, i)} className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
              <div className="flex-[1_1_220px] min-w-0">
                <div className="font-medium wrap-anywhere" data-nt="1">
                  {h.n}
                </div>
                <div className="text-mid mt-0.75 leading-[1.45]">{h.w}</div>
              </div>
              {h.ok ? (
                <button
                  className="hb h-10 px-4 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
                  type="button"
                  onClick={h.add}
                >
                  Add to Nyxara
                </button>
              ) : null}
              <button
                className="hb h-10 px-4 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
                type="button"
                onClick={h.away}
              >
                Move out
              </button>
              <button
                className="hb h-10 px-4 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
                type="button"
                onClick={h.keep}
              >
                Leave it
              </button>
            </div>
          ))}
        </section>
        <section className="rounded-[18px] bg-card px-5.5 py-5 box-border">
          <div className="flex items-center gap-3">
            <div className="flex-1">
              <h2 className="m-0 text-[17px] font-semibold tracking-[-0.02em]">Backups of the game program</h2>
            </div>
            <button
              className="hb h-10 px-4 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
              type="button"
              onClick={bk}
            >
              <Icon name="plus" size={17} />
              Back up now
            </button>
          </div>
          {nob ? (
            <p className="mx-0 mt-3.5 mb-1 text-mid leading-[1.5]">
              Nyxara copies the game program here before an update replaces it. You can also make a copy now.
            </p>
          ) : null}
          {(backs || []).map((k2: any, i: number) => (
            <div key={keyOf(k2, i)} className="flex flex-wrap items-center gap-x-5 gap-y-3 px-0 py-3.75 border-b border-b-s4">
              <div className="flex-[1_1_220px]">
                <div className="font-medium">{k2.t}</div>
                <div className="text-mid mt-0.75 leading-[1.45]">{k2.x}</div>
              </div>
              <button
                className="hb h-10 px-4 py-0 border-0 rounded-[10px] bg-s4 text-tx text-[14px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border"
                type="button"
                onClick={k2.res}
              >
                <Icon name="rotate-ccw" size={17} line={1.75} />
                Restore
              </button>
              <button
                className="hi w-11 h-11 border-0 rounded-[10px] bg-s4 text-tx p-0 grid place-items-center flex-none"
                type="button"
                aria-label="Delete backup"
                onClick={k2.del}
              >
                <Icon name="trash" size={18} />
              </button>
            </div>
          ))}
        </section>
      </main>
      <footer className="flex flex-wrap justify-between gap-x-4 gap-y-1 px-7 py-3 text-[13px] text-mid flex-none">
        <span>{foot}</span>
        <span>{k.build}</span>
      </footer>
    </div>
  );
}
