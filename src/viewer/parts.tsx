import { Component } from 'react';
import { api } from '../lib/api';
import { shell } from '../lib/shell';

/* The parts of a weapon: for each slot the one that is on it. A preset is a whole set of parts, so its other slots stay empty. */
export interface Fit {
  /* The part in each slot that is not the usual one. '' leaves the slot empty. */
  parts: Record<string, string>;
  only: boolean;
  /* The number of the preset that it is, for the list. */
  preset?: string;
}
export const NO_FIT: Fit = { parts: {}, only: false };
export const isFitted = (fit?: Fit) => !!fit && (fit.only || Object.keys(fit.parts).length > 0);
const inAddress = (fit: Fit) =>
  Object.entries(fit.parts)
    .map(([slot, part]) => slot + '=' + part)
    .join(',');
/* The address of a weapon's model with these parts. */
export const builtAt = (src: any, worn: any, fit?: Fit) =>
  src && fit && isFitted(fit)
    ? src.replace(/^live\/model\//, 'live/built/' + (worn || 0) + '/' + (fit.only ? 1 : 0) + '/' + inAddress(fit) + '/')
    : src;
export const fitList = (fit: Fit) => Object.entries(fit.parts).map(([slot, part]) => ({ slot, model: part || null }));

/* front_grip: Front grip */
const plain = (slot: string) => (slot.charAt(0).toUpperCase() + slot.slice(1)).replace(/_/g, ' ');
/* A part without the name of its weapon. */
const short = (part: string, own: string) => (part.startsWith(own + '_') ? part.slice(own.length + 1) : part);

export class WeaponParts extends Component<any, any> {
  state: any = { slots: null, presets: null, known: false, busy: false, bad: '' };
  gone = false;
  box: HTMLElement | null = null;
  componentDidMount() {
    this.load(false);
  }
  componentDidUpdate(was: any) {
    const A = shell.current;
    if (A.tongue && this.box) A.tongue(this.box);
    if (was.path === this.props.path) return;
    this.setState({ slots: null, presets: null, known: false, bad: '' });
    this.load(false);
  }
  componentWillUnmount() {
    this.gone = true;
  }
  load = (read: boolean) => {
    const path = this.props.path,
      here = () => !this.gone && path === this.props.path;
    this.setState({ busy: read });
    api('rpf_weapon', path, read)
      .then(
        (x: any) =>
          here() &&
          this.setState({ ...x, busy: false, bad: read && !(x.presets || []).length ? 'Your game has no presets for this weapon.' : '' }),
      )
      .catch((why: any) => here() && this.setState({ busy: false, slots: this.state.slots || [], bad: String(why) }));
  };
  put = (slot: string, part: string | null) => {
    const parts = { ...this.props.fit.parts };
    if (part === null) delete parts[slot];
    else parts[slot] = part;
    this.props.go({ parts, only: this.props.fit.only });
  };
  preset = (at: string) => {
    const one = this.state.presets[+at];
    if (!at || !one) return this.props.go(NO_FIT);
    const parts: Record<string, string> = {};
    /* A part whose name is not known is only a number, and no file can be found by that. */
    for (const p of one.parts) if (p.slot && p.model && !/^0x/.test(p.model)) parts[p.slot.toLowerCase()] = p.model;
    this.props.go({ parts, only: true, preset: at });
  };
  save = () => {
    const A = shell.current,
      { path, worn, fit } = this.props;
    A.do('rpf_save_weapon', path, worn || 0, fitList(fit), fit.only)
      .then(A.saved)
      .catch(() => {});
  };
  render() {
    const s = this.state,
      { fit, name } = this.props,
      own = name.replace(/\.[^.]+$/, '').replace(/_(hi|mid)$/, ''),
      slots = s.slots || [];
    if (s.slots && !slots.length && !s.bad) return null;
    return (
      <section
        ref={(el) => {
          this.box = el;
        }}
      >
        <h3>
          Put together<span data-nt={1}>{slots.length || ''}</span>
          {isFitted(fit) && (
            <button className="wb" type="button" onClick={() => this.props.go(NO_FIT)}>
              As usual
            </button>
          )}
        </h3>
        {!s.slots && <p>Looking for its parts</p>}
        {s.bad && <p>{s.bad}</p>}
        {s.presets && s.presets.length > 0 && (
          <label className="tlf">
            <span>Preset</span>
            <select value={fit.preset || ''} onChange={(e) => this.preset(e.target.value)}>
              <option value="">None</option>
              {s.presets.map((p: any, i: number) => (
                <option key={i} value={i} data-nt={1}>
                  {p.name}
                </option>
              ))}
            </select>
          </label>
        )}
        {slots.map(({ slot, parts }: any) => (
          <label key={slot} className="tlf">
            <span data-nt={1}>{plain(slot)}</span>
            <select
              value={slot in fit.parts ? fit.parts[slot] || '-' : '+'}
              onChange={(e) => this.put(slot, e.target.value === '+' ? null : e.target.value === '-' ? '' : e.target.value)}
            >
              <option value="+">{fit.only ? 'Not in this preset' : 'As usual'}</option>
              <option value="-">Empty</option>
              {parts.map((p: string) => (
                <option key={p} value={p} data-nt={1}>
                  {short(p, own)}
                </option>
              ))}
            </select>
          </label>
        ))}
        <div className="wg">
          {s.slots && !s.known && (
            <button
              className="wb"
              type="button"
              disabled={s.busy}
              title="Looks through the game’s data once. That can take some minutes."
              onClick={() => this.load(true)}
            >
              {s.busy ? 'Reading the presets' : 'Read the presets'}
            </button>
          )}
          {isFitted(fit) && (
            <button className="wb" type="button" onClick={this.save}>
              Save this weapon
            </button>
          )}
        </div>
      </section>
    );
  }
}
