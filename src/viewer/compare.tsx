import { Component } from 'react';
import { Rows } from '../components/Rows';
import { api, at as address } from '../lib/api';
import { plural } from '../lib/page';
import { shell } from '../lib/shell';
import { Model3D } from './model';

/* A file of the player's own mod beside the one of the game. */
export class Compare extends Component<any, any> {
  state: any = { x: null, bad: '', over: 50, laid: false };
  gone = false;
  box: HTMLElement | null = null;
  /* Both models, whose cameras go together. */
  pair: any[] = [null, null];
  busy = false;
  componentDidMount() {
    this.load();
  }
  componentDidUpdate(was: any) {
    const A = shell.current;
    if (A.tongue && this.box) A.tongue(this.box);
    if (was.place !== this.props.place) {
      this.setState({ x: null, bad: '' });
      this.load();
    }
  }
  componentWillUnmount() {
    this.gone = true;
  }
  load = () => {
    const place = this.props.place,
      here = () => !this.gone && place === this.props.place;
    api('rpf_compare', place)
      .then((x: any) => here() && this.setState({ x }))
      .catch((why: any) => here() && this.setState({ bad: String(why) }));
  };
  own = (at: number) => (m: any) => {
    this.pair[at] = m;
    if (!m) return; // it is gone
    const paint = m.draw;
    m.draw = () => {
      paint();
      const other = this.pair[1 - at];
      if (this.busy || !other || !m.size || !other.size) return;
      this.busy = true;
      Object.assign(other, { turn: m.turn, tilt: m.tilt, mid: m.mid, far: (m.far * m.size) / other.size });
      other.draw();
      this.busy = false;
    };
  };
  side = (name: string, about: any, what: any) => (
    <section key={name} className="cmp">
      <h2>
        {name}
        <span data-nt={1}>{about.s}</span>
      </h2>
      {what}
    </section>
  );
  /* What both are, by their kind. */
  show = (x: any) => {
    const { quality } = this.props,
      s = this.state,
      both = (what: (one: any, at: number) => any) => (
        <div className="cmps">
          {this.side('In your game', x.old, what(x.old, 0))}
          {this.side('In your mod', x.new, what(x.new, 1))}
        </div>
      );
    if (x.kind === 'model')
      return both((one, at) => (
        <div className="cmpv">
          <Model3D key={one.src} src={one.src} quality={quality} own={this.own(at)} />
        </div>
      ));
    if (x.kind === 'sound') return both((one) => <audio key={one.src} controls src={address(one.src)} />);
    if (x.kind === 'picture')
      return s.laid ? (
        <div className="cmpl">
          <div>
            <img src={address(x.old.src)} alt="In your game" draggable={false} />
            <img src={address(x.new.src)} alt="In your mod" draggable={false} style={{ clipPath: `inset(0 0 0 ${s.over}%)` }} />
            <i style={{ left: s.over + '%' }} />
          </div>
          <input
            type="range"
            min="0"
            max="100"
            value={s.over}
            aria-label="How much of each picture is seen"
            onChange={(e) => this.setState({ over: +e.target.value })}
          />
        </div>
      ) : (
        both((one) => (
          <div className="cmpv">
            <img src={address(one.src)} alt="" draggable={false} />
          </div>
        ))
      );
    if (x.kind === 'text')
      return (
        <div className="cmpt sc mono">
          <Rows
            count={x.lines.length}
            height={20}
            draw={(at) => {
              const [how, text] = x.lines[at];
              return how === 2 ? (
                <div key={at} className="gap">
                  {plural(text, 'line') + ' the same'}
                </div>
              ) : (
                <div key={at} className={how < 0 ? 'old' : how > 0 ? 'new' : ''} title={text} data-nt={1}>
                  <b>{how < 0 ? '−' : how > 0 ? '+' : ''}</b>
                  {text}
                </div>
              );
            }}
          />
          {x.more > 0 && <p>{plural(x.more, 'more line') + ' are not shown.'}</p>}
        </div>
      );
    return (
      <div className="cmpb">
        <p>These files are only bytes, so there is nothing to look at.</p>
        <p>{plural(x.other, 'byte') + ' differ, the first at 0x' + x.first.toString(16).toUpperCase() + '.'}</p>
      </div>
    );
  };
  render() {
    const { x, bad, laid } = this.state;
    return (
      <div
        className="cmpw"
        ref={(el) => {
          this.box = el;
        }}
      >
        <div className="tlh">
          <h1 className="mono" data-nt={1}>
            {this.props.place}
          </h1>
          <span className="flex-1" />
          {x && x.kind === 'text' && !x.same && (
            <span className="tln">{plural(x.gone, 'line') + ' taken out, ' + plural(x.added, 'line') + ' added'}</span>
          )}
          {x && x.kind === 'picture' && !x.same && (
            <button className="wb" type="button" onClick={() => this.setState({ laid: !laid })}>
              {laid ? 'Side by side' : 'On top of each other'}
            </button>
          )}
          <button className="wb" type="button" onClick={this.props.close}>
            Back to your mod
          </button>
        </div>
        {bad ? (
          <p className="stp" role="alert">
            {bad}
          </p>
        ) : !x ? (
          <p className="stp">Opening both versions</p>
        ) : x.same ? (
          <p className="stp">Both are the same. You have not changed this file yet.</p>
        ) : (
          this.show(x)
        )}
      </div>
    );
  }
}
