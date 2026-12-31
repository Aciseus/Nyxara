import { Component } from 'react';
import { Rows } from '../components/Rows';
import { api } from '../lib/api';
import { plural } from '../lib/page';
import { shell } from '../lib/shell';
import { clockOf } from './film';
import { Model3D } from './model';
import { World3D } from './world';

/* Characters, clothes, animations, cutscenes and interiors: a list on the left, the thing itself in the middle, what belongs to it on the right. */
export const STAGES = ['Characters', 'Clothes', 'Animations', 'Cutscenes', 'Interiors'];
export const PEOPLE = {
  story: 'Story',
  women: 'Women',
  men: 'Men',
  animals: 'Animals',
};
export const SLOTS: any = {
  top: 'Tops',
  outer: 'Outerwear',
  bottom: 'Bottoms',
  full: 'One-piece',
  shoes: 'Shoes',
};
export const CUTS: any = {
  women: 'Women',
  men: 'Men',
};
/* What a clip moves, where it is not a person. */
export const MOVES: any = {
  animal: 'Animal',
  face: 'Face',
  camera: 'Camera',
  thing: 'Object',
  surface: 'Surface',
  input: 'Steering',
  gone: 'Not in your game',
  '': 'Empty',
};
export const PLAYERS = [
  {
    id: 'player_story000_01',
    n: 'Jason',
  },
  {
    id: 'player_story000_00',
    n: 'Lucia',
  },
];
export const liveOf = (...parts) => 'live/' + parts.map((p) => String(p).split('/').map(encodeURIComponent).join('/')).join('/');
export class StageOf extends Component<any, any> {
  [key: string]: any;
  /* What was read or chosen stays while the program runs. */
  static kept: any = {
    lists: {},
    sel: {},
    look: {},
    body: PLAYERS[0],
    clip: null,
  };
  state: any = {
    list: null,
    bad: '',
    a: '',
    b: '',
    sel: null,
    look: 0,
    clips: null,
    clip: '',
    at: 0,
    cast: null,
    lost: [],
    animals: [],
    who: '',
    motion: null,
    sets: [],
    inside: false,
    move: '',
  };
  componentDidMount() {
    this.open();
  }
  componentDidUpdate(was?: any) {
    const A = shell.current;
    if (A.tongue && this.box) A.tongue(this.box);
    if (was.q !== this.props.q) {
      if (this.props.kind === 'Animations') {
        clearTimeout(this.soon);
        this.soon = setTimeout(this.open, 250);
      }
    }
  }
  componentWillUnmount() {
    this.gone = true;
    clearTimeout(this.soon);
    clearInterval(this.tick);
  }
  open = () => {
    const kind = this.props.kind,
      kept = StageOf.kept,
      calls = {
        Characters: ['stage_people'],
        Clothes: ['stage_clothes'],
        Animations: ['rpf_list', 'animations', this.props.q || '', '', 3000],
        Cutscenes: ['stage_scenes'],
        Interiors: ['world_interiors'],
      }[kind];
    const show = (list?: any) => {
      if (this.gone || kind !== this.props.kind) return;
      this.setState({
        list,
        bad: '',
      });
      const at = kept.sel[kind];
      if (at && !this.state.sel) {
        const one = list.find((r) => this.key(r) === at);
        if (one) this.pick(one);
      }
    };
    if (kept.lists[kind] && kind !== 'Animations' && kept.game === this.props.game) return show(kept.lists[kind]);
    if (kept.game !== this.props.game) {
      kept.lists = {};
      kept.game = this.props.game;
    }
    const mark = (this.mark = (this.mark || 0) + 1);
    api(calls[0], ...calls.slice(1))
      .then((r) => {
        if (mark !== this.mark) return;
        const list = kind === 'Animations' ? r.rows : r;
        if (kind === 'Animations') this.all = r.n;
        else kept.lists[kind] = list;
        show(list);
      })
      .catch(
        (why) =>
          !this.gone &&
          mark === this.mark &&
          this.setState({
            bad: String(why),
          }),
      );
  };
  key = (r?: any) =>
    ({
      Characters: r.id,
      Clothes: r[0],
      Animations: r.path,
      Cutscenes: r.n,
      Interiors: 'i' + r.id,
    })[this.props.kind];
  row = (r?: any) =>
    ({
      Characters: () => [r.n, r.looks > 1 ? r.looks + ' looks' : ''],
      Clothes: () => [
        r[1]
          .replace(/_full$/, '')
          .replace(/_[mf][rbox]1_/, ' ')
          .replace(/_/g, ' '),
        CUTS[r[3]],
      ],
      Animations: () => [
        String(r.n)
          .replace(/\.[^.]+$/, '')
          .replace(/^.*@(?=[^@]+@[^@]+@[^@]+$)/, ''),
        r.s,
      ],
      Cutscenes: () => [r.n, clockOf(r.long || 0)],
      Interiors: () => [r.n, r.things],
    })[this.props.kind]();
  found = () => {
    const q = (this.props.q || '').trim().toLowerCase(),
      k = this.props.kind,
      s = this.state,
      called = k === 'Cutscenes' && q ? this.called() : null;
    return (s.list || []).filter((r) =>
      k === 'Characters'
        ? (!s.a || r.g === s.a) && (!q || (r.n + ' ' + r.id).toLowerCase().includes(q))
        : k === 'Clothes'
          ? (!s.a || r[2] === s.a) && (!s.b || r[3] === s.b) && (!q || (r[1] + ' ' + this.row(r)[0]).includes(q))
          : k === 'Animations'
            ? true
            : k === 'Cutscenes'
              ? !q || (r.n + ' ' + r.cast.map((c) => c + ' ' + (called.get(c) || '')).join(' ')).toLowerCase().includes(q)
              : !q || (r.n + ' ' + r.map).toLowerCase().includes(q),
    );
  };
  pick = (r?: any) => {
    const kind = this.props.kind,
      kept = StageOf.kept;
    kept.sel[kind] = this.key(r);
    const o: any = {
      sel: r,
      clips: null,
      clip: '',
      at: 0,
      cast: null,
      lost: [],
      animals: [],
      who: '',
      motion: null,
      sets: [],
      inside: false,
      move: '',
      colour: 0,
      colours: 1,
    };
    if (kind === 'Characters') {
      o.look = kept.look[r.id] === undefined ? r.full : kept.look[r.id];
      kept.body = {
        id: r.id,
        n: r.n,
        look: o.look,
      };
    }
    this.setState(o, () => kind === 'Cutscenes' && this.section(0));
    if (kind === 'Clothes')
      api('stage_colours', r[0])
        .then(
          (n) =>
            this.state.sel === r &&
            this.setState({
              colours: n,
            }),
        )
        .catch(() => {});
    if (kind === 'Animations')
      api('stage_clips', r.path)
        .then(({ clips, animals }) => {
          if (this.gone || this.state.sel !== r) return;
          this.setState({
            clips,
            animals,
          });
          const can = clips.filter((c) => this.shows(c)),
            first =
              ['move', 'idle', 'base'].map((n) => can.find((c) => c[0] === n)).find(Boolean) ||
              can.find((c) => c[2] !== 'thing') ||
              can[0] ||
              clips[0];
          if (first) this.clip(first);
        })
        .catch(
          (why) =>
            this.state.sel === r &&
            this.setState({
              clips: [],
              move: String(why),
            }),
        );
  };
  /* Whether there is a model in the game that this clip moves. */
  shows = (c?: any) => c[2] === 'person' || c[2] === 'animal' || !!c[3];
  clip = (c?: any) => {
    const path = this.state.sel.path,
      [name, , moves, model] = c,
      why: any = {
        face: 'This clip moves a face only. Nyxara does not show expressions yet.',
        camera: 'This clip moves a camera, so there is nothing to see.',
        thing: 'This clip moves an object, and the game’s files do not say which model it is.',
        surface: 'This clip moves the picture on an object, and the game’s files do not say which model it is.',
        input: 'This clip holds the steering and pedals of a recorded drive. There is nothing to see in it.',
        gone: 'The movement of this clip is not in your game files.',
        '': 'This clip only holds values for the game. Nothing in it can be seen.',
      };
    if (!this.shows(c))
      return this.setState({
        clip: c,
        motion: null,
        move: why[moves],
      });
    if (moves === 'person')
      StageOf.kept.clip = {
        path,
        name,
        n: this.row(this.state.sel)[0] + ', ' + name,
      };
    this.setState({
      clip: c,
      motion: [liveOf('motion', moves === 'input' ? name.replace(/_input$/, '') : name, path)],
      move: '',
      model,
    });
  };
  /* Who shows a clip: an animal of the kind it is for, or somebody of the story. A clip says in its name if it is for a woman. */
  body = () => {
    const s = this.state,
      c = s.clip;
    if (!c || !this.shows(c) || c[3]) return null;
    if (c[2] === 'animal') {
      const a = s.animals.find((x) => x[0] === s.who) || s.animals[0];
      return a
        ? {
            id: a[0],
            look: a[1],
            all: s.animals.map((x) => ({
              id: x[0],
            })),
          }
        : null;
    }
    const kept = StageOf.kept.body,
      all = PLAYERS.concat(PLAYERS.some((x) => x.id === kept.id) || /^cr/.test(kept.id) ? [] : [kept]),
      one = all.find((x) => x.id === s.who) || PLAYERS[/female|lucia|woman|_fem/.test(String(s.sel.n) + c[0]) ? 1 : 0];
    return {
      id: one.id,
      look: this.fullOf(one.id),
      all,
    };
  };
  /* The names of characters as the list of characters has them. */
  called = () => new Map((StageOf.kept.lists.Characters || []).map((r) => [r.id, r.n]));
  /* All who are in one section of a scene, with the look they have in the list of characters. Several of the same crowd each get another of its looks. */
  castOf = (one?: any, at?: any) => {
    const x = one.sections[at];
    if (!x) return null;
    const by = new Map(StageOf.kept.lists.Characters.map((r) => [r.id, r])),
      seen = new Map(),
      lookOf = (id?: any) => {
        const r: any = by.get(id),
          n = seen.get(id) || 0;
        seen.set(id, n + 1);
        return r ? (r.full + (/^(cs_|player_|cr)/.test(id) ? 0 : n)) % r.looks : 0;
      },
      actor = (key?: any, src?: any) => ({
        key,
        src,
        motion: liveOf('motion', key, x.path),
        hidden: x.hidden[key] || [],
        stand: x.stands[key],
      });
    return {
      of: one.n,
      long: x.long,
      shots: x.shots.map(([from, to, camera, start]) => [from, to, liveOf('motion', camera, x.path), start]),
      actors: x.cast
        .map(([key, id]) => actor(key, liveOf('person', lookOf(id), id)))
        .concat(x.props.map(([key, path]) => actor(key, liveOf('model', path)))),
    };
  };
  section = (at?: any) => {
    const one = this.state.sel;
    if (!one || !one.sections[at]) return false;
    if (!StageOf.kept.lists.Characters) {
      this.needPeople(() => this.state.sel === one && this.section(at));
      this.setState({
        at,
        cast: null,
      });
      return true;
    }
    this.setState({
      at,
      lost: [],
      cast: this.castOf(one, at),
      after: this.castOf(one, at + 1),
    });
    return true;
  };
  next = () => this.section(this.state.at + 1);
  look = (n?: any) => {
    const r = this.state.sel;
    StageOf.kept.look[r.id] = n;
    StageOf.kept.body = {
      id: r.id,
      n: r.n,
      look: n,
    };
    this.setState({
      look: n,
    });
  };
  fullOf = (id?: any) => {
    const l = StageOf.kept.lists.Characters,
      r = l && l.find((x) => x.id === id);
    return r ? (StageOf.kept.look[id] === undefined ? r.full : StageOf.kept.look[id]) : null;
  };
  needPeople = (then?: any) => {
    if (this.asked && !then) return;
    this.asked = true;
    api('stage_people')
      .then((l) => {
        StageOf.kept.lists.Characters = l;
        if (this.gone) return;
        if (then) then();
        else this.forceUpdate();
      })
      .catch(
        (why) =>
          !this.gone &&
          this.setState({
            move: String(why),
          }),
      );
  };
  src = () => {
    const s = this.state,
      k = this.props.kind;
    if (!s.sel) return '';
    if (k === 'Characters') return liveOf('person', s.look, s.sel.id);
    if (k === 'Clothes') return liveOf('garment', s.colour, s.sel[0]);
    if (k === 'Animations') {
      if (!s.clip || !this.shows(s.clip)) return '';
      if (s.clip[3]) return liveOf('model', s.clip[3]);
      const b = this.body();
      if (!b) return '';
      if (b.look === null) {
        this.needPeople();
        return '';
      }
      return liveOf('person', b.look, b.id);
    }
    return '';
  };
  own = (m?: any) => {
    this.m = m;
  };
  title = () => (this.state.sel ? this.row(this.state.sel)[0] : '');
  shot = () => {
    const A = shell.current,
      data = this.m && this.m.shot();
    if (data)
      A.do('save_picture', this.title(), data)
        .then(A.saved)
        .catch(() => {});
  };
  /* What stands there as a model for other programs, with the clip that moves it. */
  keep = () => {
    const A = shell.current,
      s = this.state,
      k = this.props.kind,
      last = StageOf.kept.clip,
      clip = k === 'Animations' && s.clip && s.clip[2] !== 'surface' ? [s.sel.path, s.clip[2] === 'input' ? s.clip[0].replace(/_input$/, '') : s.clip[0]] : k === 'Characters' && s.motion && last ? [last.path, last.name] : [],
      body = k === 'Animations' && !s.clip[3] ? this.body() : null,
      what =
        k === 'Characters'
          ? ['person', s.sel.id, s.look]
          : k === 'Clothes'
            ? ['garment', s.sel[0], s.colour]
            : body
              ? ['person', body.id, body.look]
              : ['model', s.clip[3], 0];
    A.do('stage_save', ...what, clip, k === 'Characters' ? StageOf.kept.hair || '' : '')
      .then(A.saved)
      .catch(() => {});
  };
  /* An interior with the things in it, and with the sets that are chosen. */
  keepInside = () => {
    const A = shell.current,
      s = this.state;
    A.do('interior_save', s.sel.id, s.sets)
      .then((x) => {
        A.saved(x);
        if (x && x.missing)
          A.toast('Some things are missing', plural(x.missing, 'thing') + ' of this interior have a model that is not known.');
      })
      .catch(() => {});
  };
  render() {
    const s = this.state,
      P = this.props,
      A = shell.current,
      k = P.kind,
      all = this.found(),
      one = s.sel,
      src = this.src(),
      kept = StageOf.kept,
      body = k === 'Animations' && one ? this.body() : null,
      part = k === 'Cutscenes' && one ? one.sections[s.at] : null,
      called = part ? this.called() : null;
    const btn = (t?: any, go?: any, o?: any) => (
        <button key={t} className="wb" type="button" onClick={go} {...o}>
          {t}
        </button>
      ),
      line = (t?: any, v?: any) => (
        <div key={t} className="wl">
          <span>{t}</span>
          <span className="mono" data-nt={1}>
            {v}
          </span>
        </div>
      ),
      sel = (label?: any, value?: any, opts?: any, go?: any) => (
        <select key={label} aria-label={label} value={value} onChange={(e) => go(e.target.value)}>
          {opts.map(([v, t, raw]) => (
            <option key={v} value={v} data-nt={raw ? 1 : undefined}>
              {t}
            </option>
          ))}
        </select>
      ),
      names = (t?: any, l?: any) =>
        l.length > 0 && (
          <section key={t}>
            <h3>
              {t}
              <span data-nt={1}>{l.length}</span>
            </h3>
            {l.slice(0, 200).map((n) => (
              <div key={n} className="stn mono" data-nt={1}>
                {n}
              </div>
            ))}
          </section>
        );
    const count = k === 'Animations' ? this.all || all.length : all.length,
      wait = {
        Characters: 'Reading who wears what',
        Clothes: 'Sorting the clothes',
        Animations: 'Opening the list',
        Cutscenes: 'Reading the scenes',
        Interiors: 'Reading the interiors',
      }[k],
      hint = {
        Characters: 'Choose somebody',
        Clothes: 'Choose a garment',
        Animations: 'Choose a set of animations',
        Cutscenes: 'Choose a scene',
        Interiors: 'Choose an interior',
      }[k];
    const tools = (
      <div className="sht">
        <b className="mono stt" data-nt={1}>
          {this.title()}
        </b>
        <span className="flex-1" />
        {k === 'Characters' &&
          one &&
          one.looks > 1 && [
            btn('‹', () => this.look((s.look + one.looks - 1) % one.looks), {
              'aria-label': 'Look before',
            }),
            <span key="n" className="mono" data-nt={1}>
              {s.look + 1 + ' / ' + one.looks}
            </span>,
            btn('›', () => this.look((s.look + 1) % one.looks), {
              'aria-label': 'Next look',
            }),
          ]}
        {k === 'Clothes' &&
          one &&
          s.colours > 1 && [
            btn(
              '‹',
              () =>
                this.setState({
                  colour: (s.colour + s.colours - 1) % s.colours,
                }),
              {
                'aria-label': 'Colour before',
              },
            ),
            <span key="c" className="mono" data-nt={1} title={s.colour ? 'A colourway the characters wear' : 'As its own pictures show it'}>
              {s.colour + 1 + ' / ' + s.colours}
            </span>,
            btn(
              '›',
              () =>
                this.setState({
                  colour: (s.colour + 1) % s.colours,
                }),
              {
                'aria-label': 'Next colour',
              },
            ),
          ]}
        {k === 'Characters' &&
          one &&
          kept.clip &&
          btn(
            s.motion ? 'Stand still' : 'Play the last clip',
            () =>
              this.setState({
                motion: s.motion ? null : [liveOf('motion', kept.clip.name, kept.clip.path)],
              }),
            {
              title: kept.clip.n,
            },
          )}
        {k === 'Animations' &&
          body &&
          body.all.length > 1 &&
          sel(
            'Shown on',
            body.id,
            body.all.map((x) => [x.id, x.n || x.id, true]),
            (who) =>
              this.setState({
                who,
              }),
          )}
        {k === 'Cutscenes' &&
          one &&
          one.sections.length > 1 && [
            btn('‹', () => this.section((s.at + one.sections.length - 1) % one.sections.length), {
              'aria-label': 'Section before',
            }),
            <span key="n" className="mono" data-nt={1}>
              {s.at + 1 + ' / ' + one.sections.length}
            </span>,
            btn('›', () => this.section((s.at + 1) % one.sections.length), {
              'aria-label': 'Next section',
            }),
          ]}
        {one && (src || s.cast) && btn('Frame', () => this.m && this.m.frame())}
        {one && (src || s.cast) && btn('Picture', this.shot)}
        {k === 'Characters' &&
          one &&
          src &&
          sel(
            'Hair in the saved file',
            kept.hair || '',
            [
              ['', 'Hair as ribbons'],
              ['cards', 'Hair as cards'],
              ['lines', 'Only the hair, as lines'],
              ['alembic', 'Only the hair, as Alembic'],
            ],
            (hair) => {
              StageOf.kept.hair = hair;
              this.forceUpdate();
            },
          )}
        {k === 'Characters' && one && src && (kept.hair === 'lines' || kept.hair === 'alembic')
          ? btn('Save the hair', this.keep, { title: 'Every single hair as a curve, for Blender and Unreal' })
          : one &&
            src &&
            ['Characters', 'Clothes', 'Animations'].includes(k) &&
            btn('Save as glTF', this.keep, { title: 'With its bones, and the clip that is playing' })}
      </div>
    );
    const middle =
      k === 'Interiors' ? (
        one ? (
          s.inside ? (
            <World3D key={one.id} to={one.at} inside sets={s.sets} quality={P.quality} show={P.show} flat={P.files} />
          ) : (
            <div className="shv">
              <div className="wmsg [pointer-events:auto]">
                <div>
                  <p>{plural(one.things, 'thing') + ' in ' + plural(one.rooms.length, 'room')}</p>
                  {btn('Show it on the map', () =>
                    this.setState({
                      inside: true,
                    }),
                  )}
                </div>
              </div>
            </div>
          )
        ) : (
          <div className="shv">
            <div className="wmsg">{hint}</div>
          </div>
        )
      ) : (
        <div className="shv">
          {!one ? (
            <div className="wmsg">{s.list ? hint : ''}</div>
          ) : k === 'Cutscenes' && s.cast ? (
            <Model3D
              cast={s.cast}
              after={s.after}
              quality={P.quality}
              own={this.own}
              end={this.next}
              lost={(lost) =>
                this.setState({
                  lost,
                })
              }
            />
          ) : src ? (
            <Model3D src={src} quality={P.quality} own={this.own} motion={s.motion} />
          ) : (
            <div className="wmsg">
              {s.move ||
                (k === 'Animations' && !s.clips
                  ? 'Reading the clips'
                  : k === 'Animations' && s.clip && !body && s.clip[2] === 'animal'
                    ? 'The game’s files do not say which animal this clip is for.'
                    : k === 'Animations' && s.clips && !s.clips.length
                      ? 'There are no clips in this file.'
                      : 'Reading who wears what')}
            </div>
          )}
          {src && s.move && <div className="mbar">{s.move}</div>}
        </div>
      );
    const gone = part ? part.gone.concat(s.lost) : [];
    return (
      <div
        className="stage"
        ref={(el) => {
          this.box = el;
        }}
      >
        <aside className="side stl" aria-label={k}>
          <div className="sth">
            <span className="mono" data-nt={1}>
              {s.list ? count.toLocaleString('en') : ''}
            </span>
            <span className="flex-1" />
            {k === 'Characters' &&
              sel('Group', s.a, [['', 'Everybody']].concat(Object.entries(PEOPLE)), (a) =>
                this.setState({
                  a,
                }),
              )}
            {k === 'Clothes' &&
              sel('Kind of garment', s.a, [['', 'All clothes']].concat(Object.entries(SLOTS)), (a) =>
                this.setState({
                  a,
                }),
              )}
            {k === 'Clothes' &&
              sel('Cut', s.b, [['', 'Both cuts']].concat(Object.entries(CUTS)), (b) =>
                this.setState({
                  b,
                }),
              )}
            {btn('Files', P.files, {
              title: 'The files themselves, to save or edit',
            })}
          </div>
          <div className="sc stb">
            <div>
              {s.bad ? (
                <p className="stp">{s.bad}</p>
              ) : !s.list ? (
                <p className="stp">{wait}</p>
              ) : !all.length ? (
                <p className="stp">Nothing here matches your filter.</p>
              ) : (
                <Rows
                  key={s.a + s.b + P.q}
                  count={all.length}
                  height={34}
                  draw={(at) => {
                    const r = all[at],
                      id = this.key(r),
                      [n, x] = this.row(r);
                    return (
                      <button
                        key={id}
                        className={'rw str' + (one && this.key(one) === id ? ' on' : '')}
                        type="button"
                        title={r.path ? r.n : n}
                        onClick={() => this.pick(r)}
                      >
                        <span data-nt={1}>{n}</span>
                        <small data-nt={typeof x === 'number' ? 1 : undefined}>{x}</small>
                      </button>
                    );
                  }}
                />
              )}
            </div>
          </div>
        </aside>
        <div className="shm">
          {one && tools}
          {middle}
        </div>
        {one && (
          <aside className="side sc shs sts" aria-label="Details">
            <div>
              {k === 'Characters' && (
                <section>
                  <h3>Character</h3>
                  {line('Name', one.id)}
                  {line('Looks', one.looks)}
                </section>
              )}
              {k === 'Clothes' && (
                <section>
                  <h3>Garment</h3>
                  {line('Name', one[1])}
                  <div className="wl">
                    <span>Kind</span>
                    <span>{SLOTS[one[2]]}</span>
                  </div>
                  <div className="wl">
                    <span>Cut</span>
                    <span>{CUTS[one[3]]}</span>
                  </div>
                  <p>Shown on the game’s own body of this cut, with plain clothes for the rest.</p>
                  <div className="wg">
                    {btn('Show in Explorer', () =>
                      P.show({
                        path: one[0],
                        n: one[0].split('/').pop(),
                        t: '',
                        s: '',
                      }),
                    )}
                  </div>
                </section>
              )}
              {k === 'Animations' && (
                <section>
                  <h3>
                    Clips<span data-nt={1}>{s.clips ? s.clips.length : ''}</span>
                  </h3>
                  {!s.clips ? (
                    <p>Reading the clips</p>
                  ) : !s.clips.length ? (
                    <p>There are no clips in this file.</p>
                  ) : (
                    s.clips.slice(0, 600).map((c) => (
                      <button
                        key={c[0]}
                        className={'rw str' + (s.clip === c ? ' on' : '')}
                        type="button"
                        title={c[0]}
                        onClick={() => this.clip(c)}
                        style={
                          this.shows(c)
                            ? null
                            : {
                                opacity: 0.55,
                              }
                        }
                      >
                        <span data-nt={1}>{c[0]}</span>
                        {MOVES[c[2]] && <small>{MOVES[c[2]]}</small>}
                        <small className="mono" data-nt={1}>
                          {c[1].toFixed(1) + ' s'}
                        </small>
                      </button>
                    ))
                  )}
                </section>
              )}
              {part && [
                <section key="s">
                  <h3>
                    Sections<span data-nt={1}>{one.sections.length}</span>
                  </h3>
                  {one.sections.map((x, i) => (
                    <button
                      key={x.path}
                      className={'rw str' + (i === s.at ? ' on' : '')}
                      type="button"
                      title={x.p || one.n}
                      onClick={() => this.section(i)}
                    >
                      <span data-nt={1}>{x.p || one.n}</span>
                      <small className="mono" data-nt={1}>
                        {clockOf(x.long)}
                      </small>
                    </button>
                  ))}
                </section>,
                <section key="c">
                  <h3>
                    Cast<span data-nt={1}>{part.cast.length}</span>
                  </h3>
                  {part.cast.map(([n, id]) => (
                    <div key={n} className="wl" title={id}>
                      <span className="mono flex-1 w-auto" data-nt={1}>
                        {n}
                      </span>
                      <span data-nt={1}>{called.get(id) || id}</span>
                    </div>
                  ))}
                </section>,
                names(
                  'Props',
                  part.props.map((x) => x[0]),
                ),
                gone.length > 0 && (
                  <section key="g">
                    <h3>
                      Not shown<span data-nt={1}>{gone.length}</span>
                    </h3>
                    <p>The game’s files do not name a model for these, or it could not be read, so they are left out.</p>
                    {gone.map((n) => (
                      <div key={n} className="stn mono" data-nt={1}>
                        {n}
                      </div>
                    ))}
                  </section>
                ),
                <section key="f">
                  <h3>Filmed</h3>
                  {line('Cameras', part.shots.length)}
                  {part.at && line('Place', part.at.map((v) => Math.round(v)).join(', '))}
                </section>,
              ]}
              {k === 'Interiors' && [
                <section key="a">
                  <h3>Interior</h3>
                  {line('Place', one.at.map((v) => Math.round(v)).join(', '))}
                  {line('Map file', one.map)}
                  {line('Things', one.things)}
                  {one.things > 0 &&
                    btn('Save as glTF', this.keepInside, {
                      title: 'The interior with all that stands in it, and what is ticked under “Can be put in”',
                    })}
                </section>,
                <section key="r">
                  <h3>
                    Rooms<span data-nt={1}>{one.rooms.length}</span>
                  </h3>
                  {one.rooms.map(([n, c], i) => (
                    <div key={i} className="wl">
                      <span className="mono flex-1 w-auto" data-nt={1}>
                        {n}
                      </span>
                      <span className="mono" data-nt={1}>
                        {c}
                      </span>
                    </div>
                  ))}
                </section>,
                one.sets.length > 0 && (
                  <section key="s">
                    <h3>
                      Can be put in<span data-nt={1}>{one.sets.length}</span>
                    </h3>
                    {one.sets.map(([n, first, c]) => (
                      <label key={first + n} className="wc">
                        <input
                          type="checkbox"
                          checked={s.sets.some((x) => x[0] === first)}
                          onChange={() =>
                            this.setState({
                              inside: true,
                              sets: s.sets.some((x) => x[0] === first) ? s.sets.filter((x) => x[0] !== first) : s.sets.concat([[first, c]]),
                            })
                          }
                        />
                        <span data-nt={1}>{n}</span>
                        <small className="mono" data-nt={1}>
                          {c}
                        </small>
                      </label>
                    ))}
                  </section>
                ),
              ]}
            </div>
          </aside>
        )}
      </div>
    );
  }
}
/* Each section starts afresh, so that nothing chosen in one is drawn in another. */
export const Stage = (p?: any) => <StageOf key={p.kind} {...p} />;
