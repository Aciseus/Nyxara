import { Icon } from './Icon';

/* Minimise, maximise and close, at the top right of every page. */
export function WindowButtons({ k }: { k: any }) {
  return (
    <div className="flex justify-end px-1 pt-0.5 pb-0 flex-none">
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
  );
}
