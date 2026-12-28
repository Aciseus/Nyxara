import { Icon } from '../components/Icon';
import type { Shown } from '../lib/page';

/* The first page. */
export function Welcome({ v: { agree, k, no, ok, tick } }: Shown) {
  return (
    <div className="min-h-full flex flex-wrap bg-amb text-tx [font-family:'Geist',_sans-serif] text-[15px]">
      <div className="flex-[1_1_400px] min-h-105 box-border p-3.5 pr-0 flex">
        <div className="relative flex-1 overflow-hidden rounded-[26px] [background:radial-gradient(58%_46%_at_30%_22%,_rgba(165,28,179,.34),_transparent),_radial-gradient(62%_44%_at_66%_62%,_rgba(255,106,34,.26),_transparent),_radial-gradient(70%_30%_at_50%_100%,_rgba(255,176,60,.10),_transparent),_#0a070b] [box-shadow:inset_0_1px_0_color-mix(in_srgb,var(--tx)_14%,transparent),_inset_0_0_0_1px_color-mix(in_srgb,var(--tx)_5%,transparent)] flex flex-col items-center justify-center">
          <div className="rise relative w-[min(70%,_430px)] -mt-17.5">
            <img
              className="block w-full aspect-[1] [filter:drop-shadow(0_18px_46px_rgba(255,90,50,.28))]"
              src="assets/logo.png"
              alt="Nyxara logo"
            />
            <img
              className="absolute left-0 top-[97%] w-full aspect-[1] [transform:scaleY(-1)] opacity-[.3] [filter:blur(3px)] [-webkit-mask-image:linear-gradient(0deg,_#000,_transparent_42%)] [mask-image:linear-gradient(0deg,_#000,_transparent_42%)]"
              src="assets/logo.png"
              alt=""
              aria-hidden="true"
            />
          </div>
          <div className="absolute left-7.5 right-7.5 bottom-6.5 flex items-baseline justify-between gap-3">
            <span className="text-[22px] font-semibold tracking-[-0.03em] text-[#FFF]">Nyxara</span>
            <span className="text-[14px] text-[#c4bcc4]">{k.ver}</span>
          </div>
        </div>
      </div>
      <main className="pg flex-[1.35_1_560px] min-w-0 flex flex-col box-border">
        <div className="flex justify-end px-1 pt-0.5 pb-0">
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
        </div>
        <div className="flex-1 flex flex-col justify-center px-14 pt-4 pb-12 max-w-200 box-border">
          <h1 className="mx-0 mt-0 mb-3 text-[48px] leading-[1.05] font-semibold tracking-[-0.045em]">Before you start modding</h1>
          <p className="mx-0 mt-0 mb-7.5 text-t2 text-[17px] leading-[1.5]">Nyxara changes how your game runs. Please read this first.</p>
          <ul className="list-none mx-0 mt-0 mb-8.5 p-0 grid grid-cols-[repeat(auto-fit,minmax(236px,1fr))] gap-x-9 gap-y-7">
            <li className="flex flex-col gap-1.25">
              <strong className="text-[16px] font-semibold">Not connected to Rockstar Games</strong>
              <span className="text-t2 text-[15px] leading-[1.5]">
                Nyxara is an unofficial fan project. It is not made by, endorsed by or connected to Rockstar Games or Take-Two Interactive.
                Grand Theft Auto is their trademark. Nyxara contains no game files and does not provide the game.
              </span>
            </li>
            <li className="flex flex-col gap-1.25">
              <strong className="text-[16px] font-semibold">You mod at your own risk</strong>
              <span className="text-t2 text-[15px] leading-[1.5]">
                Mods can crash the game, damage saves or cause other problems. Nyxara is provided as it is, without any warranty. As far as
                the law allows, its author is not responsible for what happens to your game, saves, account or computer.
              </span>
            </li>
            <li className="flex flex-col gap-1.25">
              <strong className="text-[16px] font-semibold">Mods are made by other people</strong>
              <span className="text-t2 text-[15px] leading-[1.5]">
                Nyxara's author does not make or control them. A plugin can do anything on your computer that you can. Nyxara's safety check
                is a help, not a guarantee, so only install mods from people you trust.
              </span>
            </li>
            <li className="flex flex-col gap-1.25">
              <strong className="text-[16px] font-semibold">Story mode only</strong>
              <span className="text-t2 text-[15px] leading-[1.5]">
                Never use mods online. Rockstar Games can suspend or ban accounts. Use your own copy of the game, follow its licence terms,
                and keep copies of your saves.
              </span>
            </li>
          </ul>
          <label className="agr">
            <input type="checkbox" checked={ok} onChange={tick} />
            I’ve read this and I accept the risk of modding my game.
          </label>
          <div className="flex flex-wrap items-center gap-3 mt-4.5">
            {ok ? (
              <a
                className="hb lt h-12.5 border-0 rounded-[10px] bg-prim text-on font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border text-[15px] px-6.5 py-0"
                href="#folders"
                data-save="1"
                onClick={agree}
              >
                Agree and continue
              </a>
            ) : null}
            {no ? (
              <button
                className="hb lt h-12.5 border-0 rounded-[10px] bg-prim text-on font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border text-[15px] px-6.5 py-0"
                type="button"
                disabled
              >
                Agree and continue
              </button>
            ) : null}
            <button
              className="hb h-12.5 border-0 rounded-[10px] bg-s4 text-tx font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border text-[15px] px-6 py-0"
              type="button"
              onClick={k.quit}
            >
              Quit
            </button>
          </div>
        </div>
      </main>
    </div>
  );
}
