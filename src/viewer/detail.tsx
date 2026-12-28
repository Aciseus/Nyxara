import { Component } from 'react';
import { api, at } from '../lib/api';
import { bytes, plural } from '../lib/page';
import { shell } from '../lib/shell';
import { clockOf } from './film';
import { Model3D, isWeapon, wornAt, wornPick } from './model';
import { NO_FIT, WeaponParts, builtAt, fitList, isFitted } from './parts';

/* The two larger views of one file: a sound bank with its sounds, and a model with everything it is made of. */
export const secondsOf = (s?: any) => (s === null || s === undefined ? '' : s < 60 ? s.toFixed(s < 10 ? 2 : 1) + ' s' : clockOf(s));
export class Sounds extends Component<any, any> {
  [key: string]: any;
  state: any = {
    list: null,
    bad: '',
    on: -1,
    playing: false,
    at: 0,
    pick: [],
  };
  componentDidMount() {
    this.load();
  }
  componentDidUpdate(was?: any) {
    const A = shell.current;
    if (A.tongue && this.box) A.tongue(this.box);
    if (was.path !== this.props.path) {
      this.halt();
      this.setState({
        list: null,
        bad: '',
        on: -1,
        at: 0,
        pick: [],
      });
      this.load();
    }
  }
  componentWillUnmount() {
    this.gone = true;
    this.halt();
  }
  load = () => {
    const path = this.props.path;
    api('rpf_sounds', path)
      .then(
        (list) =>
          !this.gone &&
          path === this.props.path &&
          this.setState({
            list,
          }),
      )
      .catch(
        (why) =>
          !this.gone &&
          this.setState({
            bad: String(why),
            list: [],
          }),
      );
  };
  halt = () => {
    if (this.au) {
      this.au.pause();
      this.au = null;
    }
    if (this.url) {
      URL.revokeObjectURL(this.url);
      this.url = '';
    }
  };
  play = (row?: any) => {
    const A = shell.current;
    if (row[3] === null) return;
    if (this.au && this.state.on === row[0]) {
      if (this.au.paused) this.au.play();
      else this.au.pause();
      return;
    }
    this.halt();
    const au = (this.au = new Audio());
    fetch(at('live/sound/' + row[0] + '/' + this.props.path.split('/').map(encodeURIComponent).join('/')))
      .then((r) => {
        if (!r.ok) throw new Error();
        return r.blob();
      })
      .then((b) => {
        if (this.au !== au) return;
        this.url = URL.createObjectURL(b);
        au.src = this.url;
        return au.play();
      })
      .catch(() => this.au === au && !au.src && A.wrong('This sound can’t be played.'));
    au.ontimeupdate = () =>
      this.au === au &&
      this.setState({
        at: au.currentTime,
      });
    au.onplay = () =>
      this.setState({
        playing: true,
      });
    au.onpause = () =>
      this.setState({
        playing: false,
      });
    au.onended = () =>
      this.setState({
        playing: false,
        at: 0,
      });
    this.setState({
      on: row[0],
      at: 0,
    });
  };
  save = (places?: any, kind?: any) => {
    const A = shell.current;
    A.do('rpf_save_sound', this.props.path, places, kind)
      .then(A.saved)
      .catch(() => {});
  };
  render() {
    const s = this.state,
      list = s.list || [],
      row = list.find((r) => r[0] === s.on),
      good = list.filter((r) => r[3] !== null),
      total = good.reduce((a, r) => a + r[3], 0),
      all = s.pick.length ? s.pick : good.map((r) => r[0]);
    const tri = (
        <svg width={14} height={14} viewBox="0 0 24 24" fill="currentColor" aria-hidden={true}>
          <path d="M7 4.5v15l12-7.5z" />
        </svg>
      ),
      bars = (
        <svg width={14} height={14} viewBox="0 0 24 24" fill="currentColor" aria-hidden={true}>
          <path d="M6 5h4v14H6zM14 5h4v14h-4z" />
        </svg>
      );
    return (
      <div
        className="snds"
        ref={(el) => {
          this.box = el;
        }}
      >
        <div className="sndt">
          <span>{!s.list ? 'Reading the sounds' : s.bad ? s.bad : plural(list.length, 'sound')}</span>
          {good.length ? (
            <span className="mono" data-nt={1}>
              {secondsOf(total)}
            </span>
          ) : null}
          <span className="flex-1" />
          {good.length > 1 && (
            <button className="wb" type="button" onClick={() => this.save(all, 'wav')}>
              {s.pick.length ? 'Save selected' : 'Save all'}
            </button>
          )}
        </div>
        <div className="sc sndl">
          <div>
            {list.map((r) => (
              <div key={r[0]} className={'sndr' + (r[0] === s.on ? ' on' : '')}>
                <input
                  type="checkbox"
                  disabled={r[3] === null}
                  checked={s.pick.includes(r[0])}
                  aria-label="Select"
                  onChange={() =>
                    this.setState({
                      pick: s.pick.includes(r[0]) ? s.pick.filter((x) => x !== r[0]) : s.pick.concat(r[0]),
                    })
                  }
                />
                <button
                  className="sndp"
                  type="button"
                  disabled={r[3] === null}
                  aria-label={r[0] === s.on && s.playing ? 'Pause' : 'Play'}
                  onClick={() => this.play(r)}
                >
                  {r[0] === s.on && s.playing ? bars : tri}
                </button>
                <button className="mono sndn" type="button" data-nt={1} disabled={r[3] === null} onClick={() => this.play(r)}>
                  {r[6] || r[1]}
                </button>
                <span className="sndc">{r[3] === null ? 'Can’t be played' : r[2] === 2 ? 'Stereo' : 'Mono'}</span>
                <span className="mono snds2" data-nt={1}>
                  {secondsOf(r[3])}
                </span>
                <button className="wb" type="button" disabled={r[3] === null} onClick={() => this.save([r[0]], 'wav')}>
                  Save
                </button>
              </div>
            ))}
          </div>
        </div>
        {row && (
          <div className="sndb">
            <button className="sndp" type="button" aria-label={s.playing ? 'Pause' : 'Play'} onClick={() => this.play(row)}>
              {s.playing ? bars : tri}
            </button>
            <span className="mono" data-nt={1}>
              {clockOf(s.at)}
            </span>
            <input
              type="range"
              min={0}
              max={Math.max(0.1, row[3])}
              step={0.01}
              value={Math.min(s.at, row[3])}
              aria-label="Place in the sound"
              onChange={(e) => {
                if (this.au) this.au.currentTime = +e.target.value;
                this.setState({
                  at: +e.target.value,
                });
              }}
            />
            <span className="mono" data-nt={1}>
              {clockOf(row[3])}
            </span>
            <button className="wb" type="button" onClick={() => this.save([row[0]], 'wav')}>
              Save as WAV
            </button>
            {row[4] === 11 && (
              <button className="wb" type="button" onClick={() => this.save([row[0]], 'opus')}>
                Save as Opus
              </button>
            )}
          </div>
        )}
      </div>
    );
  }
}
export const LOOKS = ['Lit (textures and lights)', 'Textures only', 'Wireframe', 'Surface directions'];
export class Shape extends Component<any, any> {
  [key: string]: any;
  state: any = {
    info: null,
    bad: '',
    look: 0,
    film: 0,
    pick: '',
    worn: 0,
    fit: NO_FIT,
  };
  componentDidMount() {
    this.load();
  }
  componentDidUpdate(was?: any) {
    const A = shell.current;
    if (A.tongue && this.box) A.tongue(this.box);
    if (was.path !== this.props.path) {
      this.setState({
        info: null,
        bad: '',
        pick: '',
        fit: NO_FIT,
      });
      this.load();
    }
  }
  componentWillUnmount() {
    this.gone = true;
    clearInterval(this.tick);
  }
  load = () => {
    const path = this.props.path;
    api('rpf_parts', path)
      .then(
        (info) =>
          !this.gone &&
          path === this.props.path &&
          this.setState({
            info,
            pick: (info.textures[0] || {}).hash || '',
          }),
      )
      .catch(
        (why) =>
          !this.gone &&
          this.setState({
            bad: String(why),
          }),
      );
  };
  own = (m?: any) => {
    this.m = m;
  };
  name = () => this.props.name.replace(/\.[^.]+$/, '');
  shot = () => {
    const A = shell.current,
      data = this.m && this.m.shot();
    if (data)
      A.do('save_picture', this.name(), data)
        .then(A.saved)
        .catch(() => {});
  };
  record = () => {
    const A = shell.current;
    if (!this.m) return;
    if (this.state.film) {
      clearInterval(this.tick);
      this.setState({
        film: 0,
      });
      return this.m.ended(this.name()).then(A.saved).catch(A.wrong);
    }
    this.m
      .record()
      .then((f) => {
        this.setState({
          film: 1,
        });
        this.tick = setInterval(
          () =>
            this.setState({
              film: f.seconds + 1,
            }),
          500,
        );
      })
      .catch(A.wrong);
  };
  render() {
    const s = this.state,
      P = this.props,
      A = shell.current,
      i = s.info,
      tex = i ? i.textures : [],
      one = tex.find((t) => t.hash === s.pick),
      btn = (t?: any, go?: any, o?: any) => (
        <button key={t} className="wb" type="button" onClick={go} {...o}>
          {t}
        </button>
      ),
      line = (t?: any, v?: any, nt?: any) => (
        <div key={t} className="wl">
          <span>{t}</span>
          <span
            {...(nt
              ? null
              : {
                  className: 'mono',
                  'data-nt': 1,
                })}
          >
            {v}
          </span>
        </div>
      ),
      size = i && i.faces ? i.hi.map((v, k) => (v - i.lo[k]).toFixed(2)).join(' × ') + ' m' : '',
      num = (v?: any) => v.toLocaleString('en'),
      title = (t?: any) => (t.name ? t.name.split('/').pop() : '0x' + t.hash.toUpperCase());
    return (
      <div
        className="shape"
        ref={(el) => {
          this.box = el;
        }}
      >
        <div className="shm">
          <div className="sht">
            <select
              aria-label="How it is shown"
              value={s.look}
              onChange={(e) =>
                this.setState({
                  look: +e.target.value,
                })
              }
            >
              {LOOKS.map((t, k) => (
                <option key={t} value={k}>
                  {t}
                </option>
              ))}
            </select>
            {isWeapon(P.name) &&
              wornPick(s.worn, (worn) =>
                this.setState({
                  worn,
                }),
              )}
            {btn('Frame', () => this.m && this.m.frame())}
            {btn('Picture', this.shot)}
            <button className={'wb' + (s.film ? ' rec' : '')} type="button" onClick={this.record}>
              {s.film
                ? [
                    'Stop recording',
                    <span key={1} className="mono" data-nt={1}>
                      {' ' + clockOf(s.film - 1)}
                    </span>,
                  ]
                : 'Record video'}
            </button>
            <span className="flex-1" />
            {btn('Export', () =>
              isFitted(s.fit)
                ? A.do('rpf_save_weapon', P.path, s.worn, fitList(s.fit), s.fit.only)
                    .then(A.saved)
                    .catch(() => {})
                : P.save(isWeapon(P.name) ? s.worn : 0),
            )}
            {btn(
              'Save as OBJ',
              () =>
                A.do(
                  'rpf_save_obj',
                  P.path,
                  isWeapon(P.name) ? s.worn : 0,
                  isFitted(s.fit) ? fitList(s.fit) : [],
                  isFitted(s.fit) && s.fit.only,
                )
                  .then(A.saved)
                  .catch(() => {}),
              { title: 'For programs that do not open glTF. Without bones and movements' },
            )}
            {btn('Save raw', P.orig)}
          </div>
          <div className="shv">
            {P.src ? (
              <Model3D
                src={isFitted(s.fit) ? builtAt(P.src, s.worn, s.fit) : isWeapon(P.name) ? wornAt(P.src, s.worn) : P.src}
                off={P.off}
                parts={P.parts}
                quality={P.quality}
                look={s.look}
                own={this.own}
              />
            ) : (
              <div className="wmsg">{P.wait || 'Building the model'}</div>
            )}
          </div>
          <div className="shf">
            {i ? (
              [plural(i.meshes, 'mesh').replace('meshs', 'meshes'), plural(i.faces, 'triangle'), size, plural(tex.length, 'texture')]
                .filter(Boolean)
                .map((t) => <span key={t}>{t}</span>)
            ) : (
              <span>{s.bad || 'Reading what it is made of'}</span>
            )}
            <span className="flex-1" />
            <span>Drag to turn, right-drag to move, scroll to come closer</span>
          </div>
        </div>
        <aside className="side sc shs" aria-label="Details">
          <div>
            {isWeapon(P.name) && !/^w_at_/i.test(P.name) && (
              <WeaponParts
                path={P.path}
                name={P.name}
                worn={s.worn}
                fit={s.fit}
                go={(fit) =>
                  this.setState({
                    fit,
                  })
                }
              />
            )}
            {P.list && P.list.length > 1 && (
              <section>
                <h3>
                  Parts<span>{P.fit}</span>
                  {btn('Show all', P.all)}
                </h3>
                {P.list.map((o) => (
                  <label key={o.key} className="wc">
                    <input type="checkbox" checked={o.on} onChange={o.go} />
                    <span data-nt={1}>{o.t}</span>
                  </label>
                ))}
              </section>
            )}
            {i && (
              <section>
                <h3>
                  Textures<span data-nt={1}>{tex.length}</span>
                  {tex.some((t) => t.file) &&
                    btn('Save all', () =>
                      A.do('rpf_save_textures', P.path, 'png')
                        .then(A.saved)
                        .catch(() => {}),
                    )}
                </h3>
                {tex.map((t) => (
                  <button
                    key={t.hash}
                    className={'rw tx1' + (t.hash === s.pick ? ' on' : '')}
                    type="button"
                    onClick={() =>
                      this.setState({
                        pick: t.hash,
                      })
                    }
                  >
                    {t.file ? <img src={at('live/png/' + t.hash)} alt="" loading="lazy" /> : <i />}
                    <span>
                      <b className="mono" data-nt={1}>
                        {title(t)}
                      </b>
                      <small data-nt={1}>{t.use.join(', ')}</small>
                    </span>
                  </button>
                ))}
                {!tex.length && <p>This model has no textures of its own.</p>}
              </section>
            )}
            {one && (
              <section>
                <h3>Selected texture</h3>
                {line('Number', '0x' + one.hash.toUpperCase())}
                {one.w ? line('Size', one.w + ' × ' + one.h + (one.levels > 1 ? ', ' + one.levels + ' levels' : '')) : null}
                {one.form ? line('Form', one.form + (one.z ? ', ' + one.z : '')) : null}
                {one.file ? line('Kept in', one.file) : <p>No texture store of your game holds this texture.</p>}
                {one.file && (
                  <div className="wg">
                    {btn('Save as PNG', () =>
                      A.do('rpf_save_texture', one.hash, title(one), 'png')
                        .then(A.saved)
                        .catch(() => {}),
                    )}
                    {btn('Save as DDS', () =>
                      A.do('rpf_save_texture', one.hash, title(one), 'dds')
                        .then(A.saved)
                        .catch(() => {}),
                    )}
                    {btn('Copy number', () => A.copy('0x' + one.hash.toUpperCase(), 'Copied'))}
                  </div>
                )}
              </section>
            )}
            {i && i.materials.length > 0 && (
              <section>
                <h3>
                  Materials<span data-nt={1}>{i.materials.length}</span>
                </h3>
                {i.materials.map((m, k) => (
                  <button
                    key={k}
                    className="rw tx1"
                    type="button"
                    disabled={!m.picture}
                    onClick={() =>
                      this.setState({
                        pick: m.picture,
                      })
                    }
                  >
                    <span>
                      <b className="mono" data-nt={1}>
                        {m.shader || '0x00000000'}
                      </b>
                      <small>{plural(m.faces, 'triangle')}</small>
                    </span>
                  </button>
                ))}
              </section>
            )}
            {i && i.shown && (
              <section>
                <h3>Detail</h3>
                {line('Shown from', i.shown)}
                <p>This file is the version seen from far away. You see the full one here; saving, editing and replacing use this file.</p>
              </section>
            )}
            <section>
              <h3>File</h3>
              {P.facts.map((f) => line(f.n, f.w))}
              {i && [
                line('Stored', bytes(i.stored) + (i.packed ? '' : '')),
                line('Compressed', i.packed ? 'Yes' : 'No', true),
                line('Encrypted', i.encrypted ? 'Yes' : 'No', true),
                i.bones ? line('Bones', num(i.bones)) : null,
              ]}
              <div className="wg">
                {P.ed && btn('Edit a copy', P.edit)}
                {P.ed && btn('Replace', P.repl)}
                {btn('Show in Explorer', P.show)}
              </div>
            </section>
          </div>
        </aside>
      </div>
    );
  }
}
