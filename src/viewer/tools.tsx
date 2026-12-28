import { Component } from 'react';
import { Rows } from '../components/Rows';
import { api, at } from '../lib/api';
import { plural } from '../lib/page';
import { shell } from '../lib/shell';
import { clockOf } from './film';
import { Model3D, isWeapon, wornAt, wornPick } from './model';
import { NO_FIT, WeaponParts, builtAt, isFitted } from './parts';

/* The Tools tab of the RPF Manager: twelve tools on the left, the one chosen in the middle, what belongs to it on the right. */
export const TOOLS = [
  ['catalog', 'Game Catalog Exporter', 'Vehicles, weapons, characters, clothes, parts, paints and shops as CSV or JSON'],
  ['collect', 'Bulk Export', 'All films, game data, height maps, walking maps, vehicles or outfits at once'],
  ['names', 'Name Finder', 'Names for the numbers inside the game’s files'],
  ['builds', 'Build Comparison', 'What changed between two builds: files, scripts, natives and text'],
  ['natives', 'Native Reference Finder', 'Every script that calls a native'],
  ['scripts', 'Script Explorer', 'Scripts as listings and readable pseudocode'],
  ['models', '3D Asset Viewer', 'Vehicles, weapons, characters and any other model'],
  ['textures', 'Texture Toolkit', 'Find, look at, save and replace textures'],
  ['audio', 'Audio Toolkit', 'Sound banks: listen, and save as WAV'],
  ['inspect', 'Resource Inspector', 'PSO, RBF0, FXDB, scripts and resource headers'],
  ['map', 'Map Editor', 'Move, turn, copy and hide what a map file places'],
  ['pack', 'Mod Packaging', 'A folder of loose files as an archive mod'],
];
/* What can be saved in one go, and what it becomes. */
export const SORTS = [
  ['films', 'Films', 'The game’s videos as they are, in folders by their sort. They can take many gigabytes.'],
  ['data', 'Game data', 'Every PSO and PSIN file as JSON, with the names of its fields.'],
  ['tables', 'Tables', 'Every RBF file as XML. Points are written as numbers.'],
  ['textures', 'Texture list', 'All textures of your game: size, form, levels, where each is kept and which are the same.'],
  ['heights', 'Height maps', 'The height of the whole map as pictures: 16 bits for map editors, grey, and with colours.'],
  ['paths', 'Walking maps', 'Where people walk and cars drive, as glTF. Roads are a part of their own.'],
  ['handling', 'Handling', 'How every vehicle drives, as one JSON file.'],
  ['vehicles', 'Vehicles', 'Every vehicle with its builds, colours, parts and lights, as one JSON file.'],
  ['weapons', 'Weapons', 'Every weapon with the parts that can be on it and its presets, as one JSON file.'],
  ['wardrobe', 'Wardrobe', 'Clothes, outfits and what each part hides, a JSON file for every character.'],
  [
    'world',
    'World data',
    'Roads, pavements, railways, water, lamps, zones, car parks and where people appear, as JSON, and as glTF to look at.',
  ],
  ['lists', 'Lists', 'Tattoos, shops and prices, number plates, liveries and more, a JSON file for each sort.'],
  ['sounds', 'Sound data', 'Which sound plays what, who says which lines, and the stations of the radio with their songs, as JSON.'],
  [
    'dialogue',
    'Dialogue',
    'Who says which line, with its text and the sound bank that has it, as one JSON file. This takes a while, because every sound bank is read.',
  ],
  ['fonts', 'Fonts', 'The fonts of the game’s menus as TrueType files.'],
  ['subtitles', 'Subtitles', 'The subtitles of the game’s films as SRT files, with what they say.'],
  ['users', 'Texture users', 'Every texture with the models that use it, and what for, as one JSON file.'],
  [
    'weather',
    'Weather and light',
    'Every weather with its light, sky and fog at each hour, and what changes them in tunnels, rooms and more, as JSON.',
  ],
  [
    'models',
    'Model list',
    'Every model of the map with its size, how far away it is drawn, at which hours it is there and its file, as one JSON file.',
  ],
  [
    'breaking',
    'Breakable things',
    'What comes apart: its parts, how much each weighs and how much it takes to break it, a JSON file for each thing.',
  ],
  ['cloth', 'Cloth', 'Flags, awnings and clothes that move by themselves: points and springs as JSON, and their shape as glTF.'],
];
export const TOOL_KINDS = [
  ['vehicles', 'Vehicles'],
  ['weapons', 'Weapons'],
  ['peds', 'Characters'],
  ['clothing', 'Clothes'],
  ['vehicle_parts', 'Vehicle parts'],
  ['paints', 'Paints'],
  ['shop_items', 'Shops'],
];
export const fixedTo = (v?: any, n?: any) => (typeof v === 'number' ? v.toFixed(n === undefined ? 2 : n) : '');
export const headingOf = (q?: any) => {
  const [x, y, z, w] = q;
  return Math.round(((Math.atan2(2 * (w * z + x * y), 1 - 2 * (y * y + z * z)) * 180) / Math.PI) * 10) / 10;
};
export class ToolsOf extends Component<any, any> {
  [key: string]: any;
  static kept: any = {
    tool: 'catalog',
  };
  state: any = {
    tool: ToolsOf.kept.tool,
    busy: '',
    bad: '',
    q: '',
    rows: null,
    n: 0,
    sel: null,
    one: null,
    more: null,
    kinds: TOOL_KINDS.map((k) => k[0]),
    form: 'csv',
    done: null,
    builds: null,
    name: '',
    a: '',
    b: '',
    cmp: null,
    view: 'code',
    edits: {},
    pick: null,
    pack: null,
    modName: '',
    places: [],
    fit: NO_FIT,
    part: 0,
    count: null,
  };
  /* The one that is open, for news of how far a long task is. */
  static now: ToolsOf | null = null;
  componentDidMount() {
    ToolsOf.now = this;
    this.open(this.state.tool);
  }
  componentDidUpdate() {
    const A = shell.current;
    if (A.tongue && this.box) A.tongue(this.box);
  }
  componentWillUnmount() {
    this.gone = true;
    if (ToolsOf.now === this) ToolsOf.now = null;
    clearTimeout(this.soon);
  }
  set = (o?: any) => {
    if (!this.gone) this.setState(o);
  };
  fail = (why?: any) =>
    this.set({
      busy: '',
      bad: String(why),
    });
  open = (tool?: any) => {
    ToolsOf.kept.tool = tool;
    this.mark = (this.mark || 0) + 1;
    this.setState({
      tool,
      busy: '',
      bad: '',
      q: '',
      rows: null,
      n: 0,
      sel: null,
      one: null,
      more: null,
      done: null,
      cmp: null,
      edits: {},
      pick: null,
      pack: null,
      places: [],
      fit: NO_FIT,
      count: null,
    });
    if (tool === 'builds') this.builds();
    if (tool === 'names')
      api('tool_words')
        .then((x) => this.set({ count: x.n }))
        .catch(this.fail);
    if (tool === 'natives' || tool === 'scripts' || tool === 'audio') this.search('', tool);
  };
  /* A search that waits for typing to stop. */
  type = (q?: any) => {
    this.setState({
      q,
    });
    clearTimeout(this.soon);
    this.soon = setTimeout(() => this.search(q, this.state.tool), 300);
  };
  search = (q?: any, tool?: any) => {
    const call = {
      natives: ['tool_natives', q],
      scripts: ['tool_scripts', q],
      models: ['tool_models', q],
      textures: ['tool_textures', q],
      inspect: ['tool_find', q],
      map: ['tool_map_files', q],
      audio: ['rpf_list', 'audio', q, '', 2000],
    }[tool];
    if (!call) return;
    const mark = (this.mark = (this.mark || 0) + 1);
    this.setState({
      busy: tool === 'natives' && !this.state.rows ? 'Reading which natives every script calls (the first time takes a minute)' : '',
      bad: '',
    });
    api(call[0], ...call.slice(1))
      .then(
        (r) =>
          mark === this.mark &&
          this.set({
            rows: r.rows,
            n: r.n,
            all: r.all,
            scripts: r.scripts,
            table: r.table,
            busy: '',
          }),
      )
      .catch((why) => mark === this.mark && this.fail(why));
  };
  /* A long task of the engine, which can be stopped. */
  long = (busy: string, call: any[], then: (x: any) => void) => {
    this.setState({ busy, part: 0, bad: '', done: null });
    api(call[0], ...call.slice(1))
      .then((x) => {
        this.set({ busy: '' });
        if (x) then(x);
      })
      .catch(this.fail);
  };
  builds = () =>
    api('tool_builds')
      .then((builds) =>
        this.set({
          builds,
          a: this.state.a || (builds[0] ? builds[0][0] : ''),
        }),
      )
      .catch(this.fail);
  /* What one row of a list opens. */
  choose = (r?: any) => {
    const t = this.state.tool,
      mark = (this.mark = (this.mark || 0) + 1),
      done = (o?: any) =>
        mark === this.mark &&
        this.set({
          busy: '',
          ...o,
        });
    this.setState({
      sel: r,
      one: null,
      more: null,
      bad: '',
      edits: {},
      pick: null,
      places: [],
      fit: NO_FIT,
    });
    if (t === 'natives') {
      this.setState({
        busy: 'Finding the scripts',
      });
      api('tool_native', r[0])
        .then((more) =>
          done({
            more,
          }),
        )
        .catch(this.fail);
    }
    if (t === 'scripts') {
      this.setState({
        busy: 'Reading the script',
      });
      api('tool_script', r.path)
        .then((one) =>
          done({
            one,
          }),
        )
        .catch(this.fail);
    }
    if (t === 'textures') {
      this.setState({
        busy: 'Reading the texture',
      });
      api('tool_texture', r.path)
        .then((one) =>
          done({
            one,
          }),
        )
        .catch(this.fail);
    }
    if (t === 'inspect') {
      this.setState({
        busy: 'Reading the file',
      });
      api('tool_inspect', r.path)
        .then((one) =>
          done({
            one,
          }),
        )
        .catch(this.fail);
    }
    if (t === 'map') {
      this.setState({
        busy: 'Reading what the map file places',
      });
      api('tool_things', r.path)
        .then((one) =>
          done({
            one,
          }),
        )
        .catch(this.fail);
    }
    if (t === 'audio') {
      this.setState({
        busy: 'Reading the bank',
      });
      api('rpf_sounds', r.path)
        .then((one) =>
          done({
            one,
          }),
        )
        .catch(this.fail);
    }
  };
  saved = (x?: any) => {
    if (!x) return;
    const A = shell.current;
    A.toast('Saved', x.path, {
      act: 'Show',
      go: () => A.do('show_saved', x.path),
    });
  };
  render() {
    const s = this.state,
      t = s.tool,
      A = shell.current,
      info = TOOLS.find((x) => x[0] === t);
    const btn = (label?: any, go?: any, o?: any) => (
      <button key={label} className="wb" type="button" onClick={go} {...o}>
        {label}
      </button>
    );
    const line = (k?: any, v?: any) => (
      <div key={k} className="wl">
        <span>{k}</span>
        <span className="mono" data-nt={1}>
          {v}
        </span>
      </div>
    );
    const pre = (text?: any) => (
      <pre className="tlp mono" data-nt={1}>
        {text}
      </pre>
    );
    const field = (label?: any, value?: any, go?: any, o?: any) => (
      <input key={label} className="tli" aria-label={label} placeholder={label} value={value} onChange={(e) => go(e.target.value)} {...o} />
    );
    const box = (...kids) => <div className="tlb">{kids}</div>;
    const searchBar = (label?: any) => (
      <div className="tlh">
        <input className="tli" aria-label={label} placeholder={label} value={s.q} onChange={(e) => this.type(e.target.value)} autoFocus />
        <span className="mono" data-nt={1}>
          {s.rows ? s.n.toLocaleString('en') : ''}
        </span>
      </div>
    );
    const list = (rows?: any, cell?: any, key?: any) => (
      <div className="tll sc">
        {!rows ? null : !rows.length ? (
          <p className="stp">
            {s.q.length < 2 && ['models', 'textures', 'inspect', 'map'].includes(t)
              ? 'Type at least two letters of a name.'
              : 'Nothing matches.'}
          </p>
        ) : (
          <Rows
            key={t + s.q}
            count={rows.length}
            height={34}
            draw={(i) => {
              const r = rows[i],
                [a, b] = cell(r),
                k = key(r, i);
              return (
                <button
                  key={k}
                  className={'rw str' + (s.sel && key(s.sel) === k ? ' on' : '')}
                  type="button"
                  title={a}
                  onClick={() => this.choose(r)}
                >
                  <span data-nt={1}>{a}</span>
                  <small className="mono" data-nt={1}>
                    {b}
                  </small>
                </button>
              );
            }}
          />
        )}
      </div>
    );
    const fileRow = (r?: any) => [r.n, r.s],
      fileKey = (r?: any) => r.path;
    let middle = null,
      right = null;
    if (t === 'catalog') {
      middle = box(
        <p>Choose the lists to save. CSV gives one spreadsheet a list; JSON gives one file with all of them.</p>,
        <div className="tlg">
          {TOOL_KINDS.map(([k, n]) => (
            <label key={k} className="wc">
              <input
                type="checkbox"
                checked={s.kinds.includes(k)}
                onChange={() =>
                  this.setState({
                    kinds: s.kinds.includes(k) ? s.kinds.filter((x) => x !== k) : s.kinds.concat([k]),
                  })
                }
              />
              <span>{n}</span>
            </label>
          ))}
        </div>,
        <div className="tlr">
          <select
            aria-label="Format"
            value={s.form}
            onChange={(e) =>
              this.setState({
                form: e.target.value,
              })
            }
          >
            <option value="csv">CSV</option>
            <option value="json">JSON</option>
          </select>
          {btn(
            s.busy ? 'Saving…' : 'Save the catalog',
            () => {
              this.setState({
                busy: 'Putting the lists together',
                done: null,
                bad: '',
              });
              api('tool_catalog', s.kinds, s.form)
                .then((done) => {
                  this.set({
                    busy: '',
                    done,
                  });
                  this.saved(done);
                })
                .catch(this.fail);
            },
            {
              disabled: !!s.busy || !s.kinds.length,
              className: 'wb wbp',
            },
          )}
        </div>,
        s.done && (
          <section>
            <h3>Saved</h3>
            {Object.entries<number>(s.done.rows).map(([k, n]) =>
              line((TOOL_KINDS.find((x) => x[0] === k) || [k, k])[1], n.toLocaleString('en') + ' rows'),
            )}
            <div className="tlr">{s.done.path && btn('Show the files', () => A.do('show_saved', s.done.path))}</div>
          </section>
        ),
        <p className="tln">
          Paints are each vehicle’s own colour, from its metadata. Shops are the game’s shop data files; their items have no names in the
          game.
        </p>,
      );
    }
    const far = s.busy && (t === 'collect' || t === 'names') && (
      <div className="tlr" role="status">
        <span>{s.busy}</span>
        <span className="mono" data-nt={1}>
          {s.part ? s.part.toFixed(1) + ' %' : ''}
        </span>
        {btn('Stop', () => api('tool_collect_stop').catch(() => {}))}
      </div>
    );
    if (t === 'collect') {
      middle = box(
        <p>Each of these saves everything of its sort from your whole game into a new folder. Your game stays as it is.</p>,
        far,
        s.done && (
          <div className="tlr">
            <span>
              {s.done.stopped ? 'Stopped. What was saved until then is there.' : s.done.n ? 'Saved' : 'Your game has nothing of this sort.'}
            </span>
            <span className="mono" data-nt={1}>
              {s.done.n ? s.done.n.toLocaleString('en') : ''}
            </span>
            {btn('Show the files', () => A.do('show_saved', s.done.path))}
          </div>
        ),
        SORTS.map(([k, n, about]) => (
          <section key={k}>
            <h3>
              {n}
              <span className="flex-1" />
              {btn(
                'Save all',
                () =>
                  this.long('Saving the files', ['tool_collect', k], (done) => {
                    this.set({ done });
                    if (done.n && !done.stopped) this.saved(done);
                  }),
                { disabled: !!s.busy, 'aria-label': 'Save all: ' + n },
              )}
            </h3>
            <p className="tln">{about}</p>
          </section>
        )),
      );
    }
    if (t === 'names') {
      const find = (list: boolean) =>
        this.long('Looking for names in your game', ['tool_words_find', list], (done) => this.set({ done, count: done.n }));
      middle = box(
        <p>
          Inside the game’s files, fields, sounds and parameters are numbers. Nyxara looks for the words they come from in your own game, so
          that data and sound lists can be read.
        </p>,
        s.count !== null && line('Known names', s.count.toLocaleString('en')),
        s.done && line('New ones', s.done.new.toLocaleString('en')),
        far,
        <div className="tlr">
          {btn('Look for more names', () => find(false), { disabled: !!s.busy })}
          {btn('Also look in a list', () => find(true), { disabled: !!s.busy })}
        </div>,
        <p className="tln">
          A list can be any text file with names in it, such as a public one. Names from your game always come first, and a name counts only
          if its number is really in the game.
        </p>,
      );
    }
    if (t === 'builds') {
      const opts = (s.builds || []).map((b) => (
        <option key={b[0]} value={b[0]} data-nt={1}>
          {b[0] + (b[1] ? ' (' + b[1] + ')' : '')}
        </option>
      ));
      const c = s.cmp,
        part = (title?: any, rows?: any, cols?: any) =>
          rows &&
          rows.length > 0 && (
            <section key={title}>
              <h3>
                {title}
                <span data-nt={1}>{rows.length.toLocaleString('en') + (rows.length >= 2000 ? '+' : '')}</span>
              </h3>
              <div className="tlt">
                {rows.slice(0, 300).map((r, i) => (
                  <div key={i} className="tltr mono" data-nt={1}>
                    {cols(r)}
                  </div>
                ))}
              </div>
            </section>
          );
      middle = box(
        <p>Keep the game as it is now under a name. After a game update, compare the kept build with the new one.</p>,
        <div className="tlr">
          {field('Name of this build', s.name, (name) =>
            this.setState({
              name,
            }),
          )}
          {btn(
            s.busy === 'keep' ? 'Keeping…' : 'Keep this build',
            () => {
              this.setState({
                busy: 'keep',
                bad: '',
              });
              api('tool_build_save', s.name)
                .then((builds) =>
                  this.set({
                    builds,
                    busy: '',
                    name: '',
                  }),
                )
                .catch(this.fail);
            },
            {
              disabled: !!s.busy || !s.name.trim(),
            },
          )}
        </div>,
        s.builds && !s.builds.length && <p className="stp">No build is kept yet.</p>,
        s.builds && s.builds.length > 0 && (
          <div className="tlr">
            <select
              aria-label="Older build"
              value={s.a}
              onChange={(e) =>
                this.setState({
                  a: e.target.value,
                })
              }
            >
              {opts}
            </select>
            <span>to</span>
            <select
              aria-label="Newer build"
              value={s.b}
              onChange={(e) =>
                this.setState({
                  b: e.target.value,
                })
              }
            >
              <option value="">The game now</option>
              {opts}
            </select>
            {btn(
              s.busy === 'cmp' ? 'Comparing…' : 'Compare',
              () => {
                this.setState({
                  busy: 'cmp',
                  cmp: null,
                  bad: '',
                });
                api('tool_build_compare', s.a, s.b)
                  .then((cmp) =>
                    this.set({
                      cmp,
                      busy: '',
                    }),
                  )
                  .catch(this.fail);
              },
              {
                disabled: !!s.busy || !s.a,
                className: 'wb wbp',
              },
            )}
          </div>
        ),
        c && (
          <section>
            <h3>{c.old + ' → ' + c.new}</h3>
            {line('Files added', c.added.toLocaleString('en'))}
            {line('Files removed', c.removed.toLocaleString('en'))}
            {line('Files changed', c.changed.toLocaleString('en'))}
            {line(
              'Scripts',
              c.scripts.added.length + ' added, ' + c.scripts.removed.length + ' removed, ' + c.scripts.changed.length + ' changed',
            )}
            {line('Natives', c.natives_new.length + ' newly called, ' + c.natives_gone.length + ' no longer called')}
            {line(
              'Text',
              c.texts_added.toLocaleString('en') +
                ' added, ' +
                c.texts_removed.toLocaleString('en') +
                ' removed, ' +
                c.texts_changed.toLocaleString('en') +
                ' changed',
            )}
          </section>
        ),
        c &&
          part(
            'Changed files by type',
            c.changed_types.concat(
              c.added_types.map((x) => ['+ ' + x[0], x[1]]),
              c.removed_types.map((x) => ['− ' + x[0], x[1]]),
            ),
            (r) => (r[0] || '(no type)') + '  ' + r[1],
          ),
        c && part('Files added', c.added_rows, (r) => r[0] + '  ' + (r[3] || 0).toLocaleString('en') + ' B'),
        c && part('Files removed', c.removed_rows, (r) => r[0]),
        c &&
          part(
            'Files changed',
            c.changed_rows,
            (r) => r[0] + '  ' + (r[2] || 0).toLocaleString('en') + ' → ' + (r[3] || 0).toLocaleString('en') + ' B',
          ),
        c &&
          part(
            'Scripts changed',
            c.scripts.added
              .map((r) => ['+ ' + r[0]])
              .concat(
                c.scripts.removed.map((r) => ['− ' + r[0]]),
                c.scripts.changed.map((r) => ['~ ' + r[0]]),
              ),
            (r) => r[0],
          ),
        c && part('Natives newly called', c.natives_new, (r) => (r[1] || 'native_' + r[0]) + '  ×' + r[2]),
        c && part('Natives no longer called', c.natives_gone, (r) => (r[1] || 'native_' + r[0]) + '  ×' + r[2]),
        c && part('Text added', c.texts_added_rows, (r) => (r[1] || '0x' + r[0]) + '  ' + r[3]),
        c && part('Text removed', c.texts_removed_rows, (r) => (r[1] || '0x' + r[0]) + '  ' + r[2]),
        c && part('Text changed', c.texts_changed_rows, (r) => (r[1] || '0x' + r[0]) + '  ' + r[2] + '  →  ' + r[3]),
      );
      right = s.builds && s.builds.length > 0 && (
        <div>
          <section>
            <h3>
              Kept builds<span data-nt={1}>{s.builds.length}</span>
            </h3>
            {s.builds.map((b) => (
              <div key={b[0]} className="tlk">
                <div>
                  <b data-nt={1}>{b[0]}</b>
                  <small className="mono" data-nt={1}>
                    {[b[1], b[2], b[3].toLocaleString('en') + ' files', b[4]].filter(Boolean).join(' · ')}
                  </small>
                </div>
                {btn(
                  'Remove',
                  () =>
                    api('tool_build_drop', b[0])
                      .then((builds) =>
                        this.set({
                          builds,
                        }),
                      )
                      .catch(this.fail),
                  {
                    'aria-label': 'Remove ' + b[0],
                  },
                )}
              </div>
            ))}
          </section>
        </div>
      );
    }
    if (t === 'natives') {
      middle = (
        <div className="tlc">
          {searchBar('Native name or address')}
          {s.table ? (
            <p className="tln">
              {plural(s.all || 0, 'native') + ' called by ' + plural(s.scripts || 0, 'script') + '. Names from ' + s.table + '.'}
            </p>
          ) : (
            s.rows && (
              <p className="tln">
                {'No table of native names was found (a mod loader’s natives.<build>.json), so natives are shown by their address.'}
              </p>
            )
          )}
          {list(
            s.rows,
            (r) => [r[1] || 'native_' + r[0], plural(r[2], 'script') + ' · ×' + r[3]],
            (r) => r[0],
          )}
        </div>
      );
      right = s.sel && (
        <div>
          <section>
            <h3>{s.sel[1] || 'native_' + s.sel[0]}</h3>
            {line('Address', '0x' + s.sel[0])}
            {line('Scripts', s.sel[2])}
            {line('Calls', s.sel[3])}
          </section>
          {s.more && (
            <section>
              <h3>
                Called by<span data-nt={1}>{s.more.length}</span>
              </h3>
              {s.more.map((m) => (
                <button
                  key={m[0]}
                  className="rw str"
                  type="button"
                  title={m[0]}
                  onClick={() => {
                    this.open('scripts');
                    setTimeout(
                      () =>
                        this.choose({
                          path: m[0],
                          n: m[1],
                        }),
                      50,
                    );
                  }}
                >
                  <span data-nt={1}>{m[1]}</span>
                  <small className="mono" data-nt={1}>
                    {'×' + m[2]}
                  </small>
                </button>
              ))}
            </section>
          )}
        </div>
      );
    }
    if (t === 'scripts') {
      const o = s.one;
      middle = s.sel ? (
        <div className="tlc">
          <div className="tlh">
            <b className="mono" data-nt={1}>
              {s.sel.n}
            </b>
            <span className="flex-1" />
            <select
              aria-label="Shown as"
              value={s.view}
              onChange={(e) =>
                this.setState({
                  view: e.target.value,
                })
              }
            >
              <option value="code">Pseudocode</option>
              <option value="asm">Listing</option>
            </select>
            {btn('Save', () => A.do('tool_save_script', s.sel.path).then(this.saved))}
            {btn('Back to the list', () =>
              this.setState({
                sel: null,
                one: null,
              }),
            )}
          </div>
          {o ? pre(o[s.view]) : <p className="stp">{s.busy}</p>}
        </div>
      ) : (
        <div className="tlc">
          {searchBar('Script name')}
          {list(s.rows, fileRow, fileKey)}
        </div>
      );
      right = o && (
        <div>
          <section>
            <h3>
              Natives it calls<span data-nt={1}>{o.calls.length}</span>
            </h3>
            {o.calls.map((c) => (
              <div key={c[0]} className="wl">
                <span className="mono flex-1 w-auto" data-nt={1}>
                  {c[1] || 'native_' + c[0]}
                </span>
                <span className="mono" data-nt={1}>
                  {'×' + c[2]}
                </span>
              </div>
            ))}
          </section>
          <p className="tln">
            The pseudocode is worked out from the listing to be read, not built again: what it cannot turn into an expression stays as the
            instruction it is.
          </p>
        </div>
      );
    }
    if (t === 'models') {
      middle = (
        <div className="tlc">
          {searchBar('Model name (car, w_pi_, prop_…)')}
          <div className="tlm">
            {list(s.rows, fileRow, fileKey)}
            <div className="tlv">
              {s.sel ? (
                <Model3D
                  key={s.sel.path}
                  src={
                    isFitted(s.fit)
                      ? builtAt('live/model/' + s.sel.path.split('/').map(encodeURIComponent).join('/'), s.worn, s.fit)
                      : wornAt('live/model/' + s.sel.path.split('/').map(encodeURIComponent).join('/'), isWeapon(s.sel.n) ? s.worn : 0)
                  }
                  quality={this.props.quality}
                />
              ) : (
                <div className="wmsg">Choose a model</div>
              )}
            </div>
          </div>
        </div>
      );
      right = s.sel && (
        <div>
          <section>
            <h3>Model</h3>
            {line('Name', s.sel.n)}
            {line('Size', s.sel.s)}
            {line('Place', s.sel.path.split('/').slice(0, -1).join('/'))}
          </section>
          {isWeapon(s.sel.n) && !/^w_at_/i.test(s.sel.n) && (
            <WeaponParts path={s.sel.path} name={s.sel.n} worn={s.worn} fit={s.fit} go={(fit) => this.setState({ fit })} />
          )}
          <div className="tlr">
            {isWeapon(s.sel.n) &&
              wornPick(s.worn || 0, (worn) =>
                this.setState({
                  worn,
                }),
              )}
            {btn('Show in Explorer', () => this.props.show(s.sel))}
          </div>
          <p className="tln">A weapon is shown put together from its first parts, as the game first shows it, until you choose others.</p>
        </div>
      );
    }
    if (t === 'textures') {
      const o = s.one;
      middle = (
        <div className="tlc">
          {searchBar('Texture name or number')}
          <div className="tlm">
            {list(s.rows, (r) => [r.n, r.s], fileKey)}
            <div className="tlv tlpic">
              {o ? <img src={at(o.src)} alt="" /> : <div className="wmsg">{s.busy || 'Choose a texture'}</div>}
            </div>
          </div>
        </div>
      );
      right = o && (
        <div>
          <section>
            <h3>Texture</h3>
            {line('Name', o.name || o.hash)}
            {line('Size', o.w + ' × ' + o.h)}
            {line('Form', o.form)}
            {line('Levels', o.levels)}
            {line('Bytes', o.z)}
            {line('Store', o.file)}
            {o.shown_level > 0 && line('Shown level', o.shown_level)}
          </section>
          {o.channels && (
            <section>
              <h3>Channels</h3>
              {o.channels.map((c, i) =>
                line('RGBA'[i] || String(i), fixedTo(c.least) + ' to ' + fixedTo(c.most) + ', middle ' + fixedTo(c.middle)),
              )}
            </section>
          )}
          <div className="tlr">
            {btn('Save PNG', () => A.do('rpf_save_texture', o.hash, o.name || o.hash, 'png').then(this.saved))}
            {btn('Save DDS', () => A.do('rpf_save_texture', o.hash, o.name || o.hash, 'dds').then(this.saved))}
            {btn('Replace', () =>
              A.do('tool_texture_replace', o.path).then(
                (x) =>
                  x &&
                  A.toast(
                    'In your mod',
                    'The picture replaces ' +
                      (o.name || o.hash) +
                      ' at ' +
                      x.w +
                      ' × ' +
                      x.h +
                      '. Install the mod under Explorer, Your mod.',
                  ),
              ),
            )}
          </div>
          <p className="tln">
            A picture that replaces a texture is brought to its size, and written in the texture’s own form when the mod is installed.
          </p>
        </div>
      );
    }
    if (t === 'audio') {
      const o = s.one,
        played = o ? o.filter((x) => x[3] !== null) : [];
      middle = (
        <div className="tlc">
          {searchBar('Bank name')}
          <div className="tlm">
            {list(s.rows, (r) => [r.n, r.g || r.s], fileKey)}
            <div className="tlv tlsc">
              {!s.sel ? (
                <div className="wmsg">Choose a sound bank</div>
              ) : !o ? (
                <p className="stp">{s.busy}</p>
              ) : (
                <div>
                  <div className="tlr">
                    <b className="mono" data-nt={1}>
                      {s.sel.n}
                    </b>
                    <span className="flex-1" />
                    {btn(
                      'Save all as WAV',
                      () =>
                        A.do(
                          'rpf_save_sound',
                          s.sel.path,
                          played.map((x) => x[0]),
                          'wav',
                        ).then(this.saved),
                      {
                        disabled: !played.length,
                      },
                    )}
                    {s.places.length > 0 &&
                      btn('Save the chosen as WAV', () => A.do('rpf_save_sound', s.sel.path, s.places, 'wav').then(this.saved))}
                  </div>
                  {o.map((x) => (
                    <div key={x[0]} className="tlsr">
                      <input
                        type="checkbox"
                        aria-label={'Choose sound ' + (x[0] + 1)}
                        disabled={x[3] === null}
                        checked={s.places.includes(x[0])}
                        onChange={() =>
                          this.setState({
                            places: s.places.includes(x[0]) ? s.places.filter((p) => p !== x[0]) : s.places.concat([x[0]]),
                          })
                        }
                      />
                      <span className="mono" data-nt={1}>
                        {String(x[0] + 1).padStart(3, ' ') + '  ' + (x[6] || x[1])}
                      </span>
                      <small className="mono" data-nt={1}>
                        {x[3] === null ? 'not playable' : clockOf(x[3]) + (x[2] > 1 ? ' · ' + x[2] + ' ch' : '')}
                      </small>
                      {x[3] !== null && (
                        <audio
                          controls
                          preload="none"
                          src={at('live/sound/' + x[0] + '/' + s.sel.path.split('/').map(encodeURIComponent).join('/'))}
                        />
                      )}
                    </div>
                  ))}
                </div>
              )}
            </div>
          </div>
        </div>
      );
    }
    if (t === 'inspect') {
      const o = s.one;
      middle = (
        <div className="tlc">
          {searchBar('File name or number')}
          <div className="tlm">
            {list(s.rows, (r) => [r.n, r.t], fileKey)}
            <div className="tlv tlsc">
              {o ? (
                o.text ? (
                  pre(o.text)
                ) : (
                  <p className="stp">Nyxara has no readable form for this kind of file; its header and first bytes are on the right.</p>
                )
              ) : (
                <div className="wmsg">{s.busy || 'Choose a file'}</div>
              )}
            </div>
          </div>
        </div>
      );
      right = o && (
        <div>
          <section>
            <h3>{o.kind}</h3>
            {line('Name', o.name)}
            {line('Magic', o.magic)}
            {line('Type', o.type === null ? '' : o.type)}
            {line('Size', o.sizes.size)}
            {line('Stored', o.sizes.stored + (o.compressed ? ', compressed' : '') + (o.encrypted ? ', encrypted' : ''))}
            {o.virtual > 0 && line('Virtual block', o.sizes.virtual)}
            {o.virtual > 0 && line('Physical block', o.sizes.physical)}
            {o.digest && line('Digest', o.digest)}
          </section>
          {o.pointers.length > 0 && (
            <section>
              <h3>Resource header</h3>
              {o.pointers.map((p, i) => line('+0x' + (8 * i).toString(16).toUpperCase().padStart(2, '0'), p))}
            </section>
          )}
          <section>
            <h3>First bytes</h3>
            {pre(
              (o.head.match(/.{1,32}/g) || [])
                .map((l, i) => (16 * i).toString(16).padStart(4, '0') + '  ' + l.match(/../g).join(' '))
                .join('\n'),
            )}
          </section>
          <div className="tlr">{btn('Show in Explorer', () => this.props.show(s.sel))}</div>
        </div>
      );
    }
    if (t === 'map') {
      const o = s.one,
        e = s.edits,
        p = s.pick,
        cur = p !== null && o ? o[p] : null,
        ed = cur ? e[p] || {} : {},
        setE = (k?: any, v?: any) =>
          this.setState({
            edits: {
              ...e,
              [p]: {
                ...ed,
                [k]: v,
              },
            },
          });
      const changes = Object.entries<any>(e).map(([i, c]) => ({
          i: Number(i),
          ...c,
        })),
        num = (label?: any, value?: any, go?: any) => (
          <label key={label} className="tlf">
            <span>{label}</span>
            <input type="number" step="any" value={value} onChange={(x) => go(x.target.value === '' ? null : Number(x.target.value))} />
          </label>
        );
      middle = !s.sel ? (
        <div className="tlc">
          {searchBar('Map file name (.zmap)')}
          {list(s.rows, fileRow, fileKey)}
        </div>
      ) : (
        <div className="tlc">
          <div className="tlh">
            <b className="mono" data-nt={1}>
              {s.sel.n}
            </b>
            <span className="mono" data-nt={1}>
              {o ? plural(o.length, 'thing') : ''}
            </span>
            <span className="flex-1" />
            {btn(
              'Put the changes in my mod',
              () =>
                A.do('tool_map_save', s.sel.path, changes).then(
                  (x) =>
                    x &&
                    (A.toast('In your mod', plural(x.n, 'change') + ' to ' + s.sel.n + '. Install the mod under Explorer, Your mod.'),
                    this.setState({
                      edits: {},
                    })),
                ),
              {
                disabled: !changes.length,
                className: 'wb wbp',
              },
            )}
            {btn('Save as glTF', () =>
              A.do('tool_map_export', s.sel.path, []).then((x) => {
                if (!x) return;
                this.saved(x);
                if (x.missing)
                  A.toast('Some things are missing', plural(x.missing, 'thing') + ' of this map file have a model that is not known.');
              }),
            )}
            {btn('Back to the list', () =>
              this.setState({
                sel: null,
                one: null,
                edits: {},
                pick: null,
              }),
            )}
          </div>
          {!o ? (
            <p className="stp">{s.busy}</p>
          ) : (
            <div className="tlt tlsc">
              {o.map((r) => {
                const c = e[r[0]] || {};
                return (
                  <button
                    key={r[0]}
                    className={'tltr tlrow mono' + (p === r[0] ? ' on' : '') + (Object.keys(c).length ? ' tled' : '')}
                    type="button"
                    data-nt={1}
                    onClick={() =>
                      this.setState({
                        pick: r[0],
                      })
                    }
                  >
                    {String(r[0] + 1).padStart(4, ' ') +
                      '  ' +
                      (r[2] || r[1]).padEnd(36, ' ') +
                      '  ' +
                      r[3].map((v) => fixedTo(v, 1)).join(', ') +
                      (c.copy ? '   + copy' : '') +
                      (c.delete ? '   hidden' : '')}
                  </button>
                );
              })}
            </div>
          )}
        </div>
      );
      right = cur && (
        <div>
          <section>
            <h3>{'Thing ' + (p + 1)}</h3>
            {line('Model', cur[2] || cur[1])}
            {line('Place', cur[3].map((v) => fixedTo(v)).join(', '))}
            {line('Heading', headingOf(cur[4]) + '°')}
            {line('Scale', cur[5].map((v) => fixedTo(v)).join(', '))}
            {line('Drawn up to', fixedTo(cur[6], 0) + ' m')}
            {!cur[7] && <p className="tln">Its values do not read as a placement; change it with care.</p>}
          </section>
          <section>
            <h3>Change</h3>
            {num('X', ed.pos ? ed.pos[0] : cur[3][0], (v) => setE('pos', [v, (ed.pos || cur[3])[1], (ed.pos || cur[3])[2]]))}
            {num('Y', ed.pos ? ed.pos[1] : cur[3][1], (v) => setE('pos', [(ed.pos || cur[3])[0], v, (ed.pos || cur[3])[2]]))}
            {num('Z', ed.pos ? ed.pos[2] : cur[3][2], (v) => setE('pos', [(ed.pos || cur[3])[0], (ed.pos || cur[3])[1], v]))}
            {num('Heading', ed.heading !== undefined ? ed.heading : headingOf(cur[4]), (v) => setE('heading', v))}
            {num('Scale across', ed.scale ? ed.scale[0] : cur[5][0], (v) => setE('scale', [v, (ed.scale || cur[5])[1]]))}
            {num('Scale up', ed.scale ? ed.scale[1] : cur[5][1], (v) => setE('scale', [(ed.scale || cur[5])[0], v]))}
            <label className="tlf">
              <span>Model</span>
              <input
                value={ed.model !== undefined ? ed.model : ''}
                placeholder={cur[2] || 'model name'}
                onChange={(x) => setE('model', x.target.value)}
              />
            </label>
            <label className="wc">
              <input type="checkbox" checked={!!ed.copy} onChange={() => setE('copy', !ed.copy)} />
              <span>Add a copy with these values (the thing itself stays)</span>
            </label>
            <label className="wc">
              <input type="checkbox" checked={!!ed.delete} onChange={() => setE('delete', !ed.delete)} />
              <span>Hide it (moved under the map: map files cannot lose a thing)</span>
            </label>
            <div className="tlr">
              {btn('Undo the changes to it', () => {
                const x: any = {
                  ...e,
                };
                delete x[p];
                this.setState({
                  edits: x,
                });
              })}
            </div>
          </section>
          <p className="tln">
            The changes go into your mod as the map file’s XML; installing the mod writes them into the game’s copy, the game’s own files
            stay as they are.
          </p>
        </div>
      );
    }
    if (t === 'pack') {
      const r = s.pack;
      middle = box(
        <p>
          A folder of loose files laid out like the game (common.rpf/data/…, x64/levels/…/file.ymap and so on) becomes an archive mod. Only
          the archives that files go into are built again; nested archives without files stay as they are.
        </p>,
        <div className="tlr">
          {btn(
            s.busy ? 'Checking…' : 'Choose a folder and check it',
            () => {
              this.setState({
                busy: 'Checking the folder',
                pack: null,
                bad: '',
              });
              api('tool_pack_check', '')
                .then((pack) =>
                  this.set({
                    pack,
                    busy: '',
                    modName: pack ? pack.folder.split(/[\\/]/).pop() : '',
                  }),
                )
                .catch(this.fail);
            },
            {
              disabled: !!s.busy,
              className: 'wb wbp',
            },
          )}
        </div>,
        r && (
          <section>
            <h3>The folder</h3>
            {line('Folder', r.folder)}
            {line('Files', r.files + ' (' + r.size + ')')}
            {line('Archives', r.archives.length)}
            {line('Nested archives', r.nested.length)}
            {line('Problems', r.errors.length ? plural(r.errors.length, 'error') : 'None')}
          </section>
        ),
        r && r.errors.length > 0 && (
          <section>
            <h3>Errors</h3>
            {r.errors.map((x, i) => (
              <p key={i} className="tlerr mono" data-nt={1}>
                {x}
              </p>
            ))}
          </section>
        ),
        r && r.warnings.length > 0 && (
          <section>
            <h3>Warnings</h3>
            {r.warnings.map((x, i) => (
              <p key={i} className="tln mono" data-nt={1}>
                {x}
              </p>
            ))}
          </section>
        ),
        r && !r.errors.length && (
          <div className="tlr">
            {field('Name of the mod', s.modName, (modName) =>
              this.setState({
                modName,
              }),
            )}
            {btn('Install', () =>
              A.do('tool_pack_install', r.folder, s.modName).then(
                (w) => w && A.toast('Installed', s.modName + (w.length ? ' (' + plural(w.length, 'warning') + ')' : '')),
              ),
            )}
            {btn('Save as a .zip', () => A.do('tool_pack_zip', r.folder, s.modName).then(this.saved))}
          </div>
        ),
      );
      right = r && (
        <div>
          <section>
            <h3>
              Built again<span data-nt={1}>{r.archives.length}</span>
            </h3>
            {r.archives.map(([a, n]) => line(a, plural(n, 'file')))}
          </section>
          {r.nested.length > 0 && (
            <section>
              <h3>
                Nested archives built again<span data-nt={1}>{r.nested.length}</span>
              </h3>
              {r.nested.map(([a, n]) => line(a, plural(n, 'file')))}
            </section>
          )}
        </div>
      );
    }
    return (
      <div
        ref={(el) => {
          this.box = el;
        }}
        className="stage tools"
      >
        <aside className="side stl" aria-label="Tools">
          <div className="sc stb">
            <div>
              {TOOLS.map(([k, n, x]) => (
                <button key={k} className={'rw str tlx' + (t === k ? ' on' : '')} type="button" title={x} onClick={() => this.open(k)}>
                  <span>{n}</span>
                  <small>{x}</small>
                </button>
              ))}
            </div>
          </div>
        </aside>
        <div className="shm">
          <div className="sht">
            <b className="stt">{info[1]}</b>
            <span className="flex-1" />
            {s.busy && s.busy.length > 6 && <span className="tln">{s.busy}</span>}
          </div>
          {s.bad && (
            <div className="tlerr" role="alert">
              {s.bad}{' '}
              <button
                className="wb"
                type="button"
                onClick={() =>
                  this.setState({
                    bad: '',
                  })
                }
              >
                OK
              </button>
            </div>
          )}
          {middle}
        </div>
        {right && (
          <aside className="side sc shs sts" aria-label="Details">
            {right}
          </aside>
        )}
      </div>
    );
  }
}
export const Tools = (p?: any) => <ToolsOf {...p} />;
