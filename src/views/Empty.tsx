import { Icon } from '../components/Icon';
import { str } from '../lib/nx';
import { at } from '../lib/api';
import type { Shown } from '../lib/page';

/* The Mods page before there is any mod. */
export function Empty({ v: { add, big, hero, k } }: Shown) {
  return (
    <div className="pg flex-[999_1_600px] min-w-0 flex flex-col">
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
      <header className="flex flex-wrap items-center gap-2.5 px-7 pt-1 pb-4.5">
        <h1 className="m-0 flex-1 text-[28px] font-semibold tracking-[-0.03em]">Mods</h1>
        <div className="relative" data-mn="1">
          <div className="hb flex rounded-[10px] overflow-hidden bg-s4 text-tx">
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
              className="hi w-10 h-11 p-0 border-0 border-l border-l-s6 bg-transparent text-inherit grid place-items-center"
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
      <main className="flex-1 px-7 py-0 flex flex-col gap-2.5">
        <section className="relative flex-1 min-h-150 rounded-[20px] overflow-hidden bg-s5" aria-label="Add your first mod">
          <img className="absolute inset-0 w-full h-full object-cover [object-position:72%_30%]" src={at(hero)} alt="" />
          <div
            className="absolute inset-0 bg-[linear-gradient(90deg,_rgba(10,8,18,.86),_rgba(10,8,18,.6)_32%,_transparent_58%)]"
            aria-hidden="true"
          />
          <div className="relative box-border max-w-117.5 p-11 text-[#FFF]">
            <h2 className="m-0 text-[46px] leading-[1.04] font-semibold tracking-[-0.045em]">{big}</h2>
            <p className="mx-0 mt-4.5 mb-7 max-w-80 text-[16px] leading-[1.5] text-[#ECECEC]">
              Drag in a .zip, .7z, .rar or folder. Nyxara checks it for conflicts before it touches your game.
            </p>
            <div className="flex flex-wrap gap-2.5">
              <button
                className="hb lt border-0 rounded-[10px] font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border h-12.5 p-0 pr-6 pl-4.5 text-[15px] bg-prim text-on"
                type="button"
                onClick={add}
              >
                <Icon name="plus" size={17} />
                Add mod
              </button>
              <a
                className="hb border-0 rounded-[10px] text-tx font-medium inline-flex items-center justify-center gap-2 no-underline whitespace-nowrap flex-none box-border h-12.5 px-5 py-0 text-[15px] bg-bg"
                href="#browse"
              >
                Browse mods
              </a>
            </div>
          </div>
        </section>
        <div className="flex flex-wrap gap-x-12 gap-y-0">
          <div className="flex-[1_1_240px] flex items-center gap-4 px-0 py-4">
            <div className="flex-1">
              <div className="font-medium">Change the order</div>
              <div className="text-[13px] text-mid mt-0.75">Drag a mod. Lower ones win.</div>
            </div>
            <div className="flex gap-1">
              <kbd className="[font-family:inherit] text-[12px] font-medium h-7 min-w-7 box-border px-2.25 py-0 rounded-[7px] bg-s4 grid place-items-center">
                <Icon name="drag" size={16} />
              </kbd>
            </div>
          </div>
          <div className="flex-[1_1_240px] flex items-center gap-4 px-0 py-4">
            <div className="flex-1">
              <div className="font-medium">Turn on or off</div>
              <div className="text-[13px] text-mid mt-0.75">Works on the selected mod.</div>
            </div>
            <div className="flex gap-1">
              <kbd className="[font-family:inherit] text-[12px] font-medium h-7 min-w-7 box-border px-2.25 py-0 rounded-[7px] bg-s4 grid place-items-center">
                Space
              </kbd>
            </div>
          </div>
          <div className="flex-[1_1_240px] flex items-center gap-4 px-0 py-4">
            <div className="flex-1">
              <div className="font-medium">Search your mods</div>
              <div className="text-[13px] text-mid mt-0.75">Jumps to the search box.</div>
            </div>
            <div className="flex gap-1">
              <kbd className="[font-family:inherit] text-[12px] font-medium h-7 min-w-7 box-border px-2.25 py-0 rounded-[7px] bg-s4 grid place-items-center">
                Ctrl
              </kbd>
              <kbd className="[font-family:inherit] text-[12px] font-medium h-7 min-w-7 box-border px-2.25 py-0 rounded-[7px] bg-s4 grid place-items-center">
                F
              </kbd>
            </div>
          </div>
        </div>
      </main>
      <footer className="flex flex-wrap justify-between gap-x-4 gap-y-1 mt-auto px-7 py-3 text-[13px] text-mid">
        <span>0 of 0 mods on, 0 errors, 0 warnings</span>
        <span>{k.build}</span>
      </footer>
    </div>
  );
}
