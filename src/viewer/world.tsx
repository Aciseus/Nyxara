import { Component } from 'react';
import { api, at } from '../lib/api';
import { shell } from '../lib/shell';
import { Film, clockOf } from './film';
import { M4 } from './model';

/* The map of the game, drawn from the user's own files. The program hands out squares of placements, models and textures by
   address (live/…); only what is near is kept. The axes are the game's: x east, y north, z up. */
export const W_STEP = 13; // numbers of 4 bytes to a placement, see crate/src/places.rs
/* Where a copy stands and which picture a part has is read from two tables, so that hundreds of parts go to the card in one call. */
export const W_VERT = `#version 300 es
#extension GL_ANGLE_multi_draw : require
precision highp float; precision highp sampler2D;
layout(location=0) in vec3 place; layout(location=1) in vec4 normal; layout(location=2) in vec2 uv;
uniform sampler2D copies, parts; uniform int from;
uniform mat4 view; uniform vec3 eye; uniform mat4 sunView; out vec3 n; out vec3 p; out vec3 t; out vec3 sh; flat out float id; flat out float has; flat out float level;
vec4 turn; vec3 spin(vec3 v){ return v + 2. * cross(turn.xyz, cross(turn.xyz, v) + turn.w * v); }
void main(){ int d = from + gl_DrawID; vec4 part = texelFetch(parts, ivec2(d & 1023, d >> 10), 0); int i = int(part.x) + gl_InstanceID; ivec2 c = ivec2((i & 511) * 3, i >> 9); vec4 a = texelFetch(copies, c, 0), b = texelFetch(copies, c + ivec2(2, 0), 0); turn = texelFetch(copies, c + ivec2(1, 0), 0);
  vec3 s = vec3(a.w, a.w, b.x); p = spin(place * s) + (a.xyz - eye); n = spin(normal.xyz / s); t = vec3(uv, part.y); has = part.z; level = part.w; id = float(i + 1); sh = (sunView * vec4(p, 1.)).xyz * .5 + .5; gl_Position = view * vec4(p, 1.); }`;
export const W_FRAG = `#version 300 es
precision highp float; precision highp sampler2DShadow; precision mediump sampler2DArray;
in vec3 n; in vec3 p; in vec3 t; in vec3 sh; flat in float id; flat in float has; flat in float level; out vec4 o;
uniform sampler2DArray picture; uniform sampler2DShadow shade; uniform float dark, picked, misty, look; uniform vec3 sun, light, sky, mist; uniform vec4 tints[7];
void main(){ vec4 tint = tints[int(level)]; vec4 c = has > .5 ? texture(picture, t) : vec4(.62, .62, .6, 1.); if (c.a < .33) discard; vec3 k = normalize(n); if (!gl_FrontFacing) k = -k;
  float lit = max(dot(k, sun), 0.);
  if (dark > .5 && lit > 0. && all(greaterThan(sh, vec3(.01))) && all(lessThan(sh, vec3(.99)))) { float s = 0.; for (int i = 0; i < 4; i++) s += texture(shade, vec3(sh.xy + vec2(float(i & 1) - .5, float(i >> 1) - .5) / 2048., sh.z - .0016)); lit *= s * .25; }
  vec3 col = look > 2.5 ? k * .5 + .5 : look > 1.5 ? tint.rgb * (.45 + .55 * abs(dot(k, normalize(-p)))) : look > .5 ? c.rgb : c.rgb * (light * lit + sky * (.62 + .38 * k.z));
  if (id == picked) col = mix(col, vec3(1., .42, .78), .42);
  o = vec4(look > .5 ? col : mix(col, mist, 1. - exp(-pow(length(p) * misty, 1.35))), 1.); }`;
export const W_DEPTH = `#version 300 es
precision highp float; precision mediump sampler2DArray; in vec3 t; flat in float has; uniform sampler2DArray picture; void main(){ if (has > .5 && texture(picture, t).a < .33) discard; }`;
export const W_PICK = `#version 300 es
precision highp float; precision mediump sampler2DArray; in vec3 t; in vec3 p; flat in float id; flat in float has; layout(location=0) out vec4 o; layout(location=1) out vec4 d; uniform sampler2DArray picture;
void main(){ if (has > .5 && texture(picture, t).a < .33) discard; o = vec4(id, length(p), p.z, 1.); d = vec4(1.); }`;
export const W_SKY_V = `#version 300 es
precision highp float; out vec2 q; void main(){ q = vec2(float(gl_VertexID & 1) * 4. - 1., float(gl_VertexID >> 1) * 4. - 1.); gl_Position = vec4(q, 1., 1.); }`;
export const W_SKY = `#version 300 es
precision highp float; in vec2 q; out vec4 o; uniform mat3 rays; uniform vec3 sun, mist, high, glow; uniform float sea, eyeZ, misty, time;
float wave(vec2 p){ return sin(p.x * .9 + time) * .5 + sin(p.y * 1.3 - time * .8) * .5 + sin((p.x + p.y) * 2.1 + time * 1.7) * .25; }
void main(){ vec3 r = normalize(rays * vec3(q, 1.)); float u = max(r.z, 0.); vec3 c = mix(mist, high, pow(u, .45)); float s = max(dot(r, sun), 0.); c += glow * (pow(s, 1800.) * 3. + pow(s, 24.) * .32); o = vec4(c, 1.); }`;
export const W_SEA_V = `#version 300 es
precision highp float; uniform mat4 view; uniform vec3 eye; out vec3 p; void main(){ vec2 q = vec2(float(gl_VertexID & 1) * 2. - 1., float(gl_VertexID >> 1) * 2. - 1.) * 40000.; p = vec3(q, -eye.z); gl_Position = view * vec4(p, 1.); }`;
export const W_SEA = `#version 300 es
precision highp float; in vec3 p; out vec4 o; uniform vec3 eye, sun, mist, high, glow, light; uniform float misty, time;
void main(){ vec2 w = p.xy + eye.xy; float f = length(p), a = exp(-f * .0035); vec2 g = vec2(cos(w.x * .31 + time) + cos((w.x + w.y) * .77 - time * 1.3) * .6, sin(w.y * .27 - time * .9) + cos((w.y - w.x) * .63 + time) * .6) * .045 * a; vec3 n = normalize(vec3(g, 1.)), e = normalize(-p), h = normalize(e + sun);
  float k = pow(1. - max(dot(e, n), 0.), 4.); vec3 c = mix(vec3(.02, .16, .22) * (light + .25), mix(mist, high, .35), .12 + .75 * k) + glow * pow(max(dot(n, h), 0.), 220.) * .8; o = vec4(mix(c, mist, 1. - exp(-pow(f * misty, 1.35))), .9); }`;
export const W_LAMP_V = `#version 300 es
precision highp float; layout(location=0) in vec3 at; layout(location=1) in vec4 col; uniform mat4 view; uniform vec3 eye; uniform float big; out vec3 c; void main(){ vec3 p = at - eye; gl_Position = view * vec4(p, 1.); gl_PointSize = big < 0. ? 7. : clamp(big * 2.4 / max(gl_Position.w, 1.), 1.5, 64.); c = big < 0. ? vec3(-1.) : col.rgb; }`;
export const W_LAMP = `#version 300 es
precision highp float; in vec3 c; out vec4 o; uniform float night; void main(){ if (c.r < 0.) { o = vec4(1.); return; } float d = length(gl_PointCoord - .5) * 2.; o = vec4(c * night * pow(max(1. - d, 0.), 1.6), 1.); }`;
export const W_LAYER_V = `#version 300 es
precision highp float; layout(location=0) in vec3 place; layout(location=1) in vec4 col; uniform mat4 view; uniform vec3 eye; out vec4 c; out vec3 p; void main(){ p = place - eye; c = col; gl_Position = view * vec4(p, 1.); }`;
export const W_LAYER = `#version 300 es
precision highp float; in vec4 c; in vec3 p; out vec4 o; void main(){ vec3 n = normalize(cross(dFdx(p), dFdy(p))); o = vec4(c.rgb * (.55 + .45 * abs(n.z)), .55); }`;
/* Grass: one plant many times. Its places are 16 bits an axis in the box of its batch, as the game keeps them. */
export const W_GRASS_V = `#version 300 es
precision highp float; layout(location=0) in vec3 place; layout(location=1) in vec4 normal; layout(location=2) in vec2 uv; layout(location=3) in vec3 at; layout(location=4) in vec4 col; layout(location=5) in vec2 slope;
uniform mat4 view; uniform vec3 eye, lo, size; uniform vec2 scale; uniform float reach; out vec3 n; out vec3 p; out vec2 t; out vec3 c;
void main(){ vec3 q = lo + at * size - eye; float a = fract(dot(at.xy, vec2(917.3, 613.7))) * 6.2832, s = mix(scale.x, scale.y, col.a) * smoothstep(1., .78, length(q) / reach); vec2 r = vec2(cos(a), sin(a)); mat3 m = mat3(r.x, r.y, 0., -r.y, r.x, 0., 0., 0., 1.); vec2 g = slope * 2. - 1.; vec3 w = m * place * s; w.z += dot(-g, w.xy); p = q + w; n = normalize(m * normal.xyz + vec3(0., 0., .8)); t = uv; c = col.rgb; gl_Position = view * vec4(p, 1.); }`;
export const W_GRASS = `#version 300 es
precision highp float; precision mediump sampler2DArray; in vec3 n; in vec3 p; in vec2 t; in vec3 c; out vec4 o; uniform sampler2DArray picture; uniform float has, misty, look, layer; uniform vec3 sun, light, sky, mist;
void main(){ vec4 k = has > .5 ? texture(picture, vec3(t, layer)) : vec4(.3, .4, .16, 1.); if (k.a < .33) discard; float g = dot(c, vec3(.33)); vec3 a = g > .24 && g < .26 || g > .95 ? k.rgb : k.rgb * mix(vec3(1.), c / max(g, .05), .5), f = normalize(n); float l = max(dot(f, sun), dot(-f, sun) * .6); vec3 q = a * (light * max(l, 0.) + sky * (.62 + .38 * f.z)); o = vec4(look > .5 ? a : mix(q, mist, 1. - exp(-pow(length(p) * misty, 1.35))), 1.); }`;
/* Everything that stands by itself as a point, coloured by its height; a model that was looked for lights up. */
export const W_POINT_V = `#version 300 es
precision highp float; layout(location=0) in vec3 at; layout(location=1) in uint model; uniform mat4 view; uniform vec3 eye; uniform uint lit; uniform float big; out vec3 c;
void main(){ gl_Position = view * vec4(at - eye, 1.); float h = clamp((at.z + 5.) / 160., 0., 1.); c = mix(mix(vec3(.16, .36, .62), vec3(.32, .72, .5), smoothstep(0., .12, h)), mix(vec3(.95, .78, .36), vec3(1., .96, .9), smoothstep(.35, 1., h)), smoothstep(.1, .4, h)); gl_PointSize = big; if (lit != 0u) { if (lit == model + 1u) { c = vec3(1., .42, .78); gl_PointSize = max(5., big); gl_Position.z -= .0002 * gl_Position.w; } else c *= .4; } }`;
export const W_POINT = `#version 300 es
precision highp float; in vec3 c; out vec4 o; void main(){ o = vec4(c, 1.); }`;

/* What the sky looks like at an hour, and what the weather does to it. */
export const W_HOURS = [
  [0, [0.05, 0.07, 0.13], [0.02, 0.03, 0.08], [0.16, 0.2, 0.32], [0.1, 0.12, 0.2]],
  [5, [0.13, 0.13, 0.22], [0.05, 0.07, 0.16], [0.2, 0.2, 0.3], [0.16, 0.17, 0.26]],
  [6.5, [0.86, 0.58, 0.46], [0.3, 0.38, 0.6], [1, 0.66, 0.42], [0.42, 0.4, 0.48]],
  [9, [0.74, 0.83, 0.92], [0.24, 0.46, 0.8], [1, 0.93, 0.82], [0.48, 0.52, 0.58]],
  [13, [0.72, 0.84, 0.95], [0.18, 0.42, 0.82], [1, 0.98, 0.92], [0.52, 0.56, 0.6]],
  [17, [0.85, 0.8, 0.76], [0.25, 0.43, 0.76], [1, 0.86, 0.66], [0.5, 0.5, 0.54]],
  [19.5, [0.95, 0.52, 0.42], [0.3, 0.28, 0.52], [1, 0.5, 0.3], [0.42, 0.35, 0.44]],
  [21, [0.2, 0.16, 0.3], [0.06, 0.07, 0.18], [0.24, 0.22, 0.36], [0.18, 0.18, 0.28]],
  [24, [0.05, 0.07, 0.13], [0.02, 0.03, 0.08], [0.16, 0.2, 0.32], [0.1, 0.12, 0.2]],
];
export const W_WEATHER: any = {
  'Clear sky': [1, 1, 0],
  Cloudy: [0.45, 1.6, 0.55],
  Foggy: [0.5, 9, 0.7],
  Stormy: [0.25, 4, 0.85],
};
/* The game's weathers, by the names of its files; how each lights the world comes from the game (live/world/weather.json). */
export const W_NAMES: any = {
  highpressure: 'High pressure',
  sunny: 'Sunny',
  misty: 'Misty',
  fog: 'Fog',
  clouds: 'Clouds',
  overcast: 'Overcast',
  overcastdark: 'Dark overcast',
  drizzle: 'Drizzle',
  rain: 'Rain',
  thunder: 'Thunder',
  thunderstorm: 'Thunderstorm',
  hurricane: 'Hurricane',
  shower: 'Shower',
  hail: 'Hail',
  sandstorm: 'Sandstorm',
  cloudscape_cloudless: 'Cloudless sky',
  cloudscape_clear: 'Clear, thin clouds',
  cloudscape_hurricane: 'Hurricane clouds',
  cloudscape_mixed_heavy: 'Heavy mixed clouds',
  cloudscape_mixed: 'Mixed clouds',
  cloudscape_scattered_clouds: 'Scattered clouds',
  cloudscape_thicklayer: 'Thick cloud layer',
  cloudscape_thinlayer: 'Thin cloud layer',
  cloudscape_tropical_storm: 'Tropical storm',
};
export const W_WAYS = [
  [255, 170, 60, 255],
  [90, 220, 190, 255],
  [90, 150, 255, 255],
];
export const W_BLOCK = 128,
  W_ROOM = [60, 260, 1200, 6000]; // rows that are passed over together, and how far a model may reach past its place
export const W_TIMES = [
  ['Dawn', 6.2],
  ['Morning', 9],
  ['Noon', 13],
  ['Afternoon', 16.5],
  ['Sunset', 19.5],
  ['Night', 23],
];
export const W_LEVELS: any = {
  0: 'Full detail',
  1: 'Low detail',
  2: 'Distance 1',
  3: 'Distance 2',
  4: 'Distance 3',
  5: 'Full detail',
  6: 'Distance 4',
};
export const W_TINTS: any = {
  0: [0.35, 0.85, 0.5, 1],
  5: [0.35, 0.7, 0.95, 1],
  1: [0.95, 0.8, 0.35, 1],
  2: [0.95, 0.55, 0.3, 1],
  3: [0.9, 0.35, 0.4, 1],
  4: [0.75, 0.4, 0.9, 1],
  6: [0.55, 0.45, 0.95, 1],
};
export const W_LOOKS = ['Lit', 'Textures only', 'Levels of detail', 'Surface directions'];

/* Room for a kind of thing inside a large buffer: free stretches, joined again when they are given back. */
export class Room {
  [key: string]: any;
  constructor(n?: any) {
    this.free = [[0, n]];
    this.n = n;
  }
  take(n?: any) {
    const i = this.free.findIndex((x) => x[1] >= n);
    if (i < 0) return -1;
    const x = this.free[i],
      at = x[0];
    x[0] += n;
    x[1] -= n;
    if (!x[1]) this.free.splice(i, 1);
    return at;
  }
  give(at?: any, n?: any) {
    const l = this.free;
    let i = l.findIndex((x) => x[0] > at);
    if (i < 0) i = l.length;
    l.splice(i, 0, [at, n]);
    if (i + 1 < l.length && at + n === l[i + 1][0]) {
      l[i][1] += l[i + 1][1];
      l.splice(i + 1, 1);
    }
    if (i && l[i - 1][0] + l[i - 1][1] === at) {
      l[i - 1][1] += l[i][1];
      l.splice(i, 1);
    }
  }
  get empty() {
    return this.free.length === 1 && this.free[0][1] === this.n;
  }
}
/* All shapes lie in a few large buffers, so that parts of different models can be drawn together. */
export class Shapes {
  [key: string]: any;
  constructor(gl?: any) {
    this.gl = gl;
    this.pages = [];
    this.made = 0;
  }
  page(points?: any, count?: any) {
    const gl = this.gl,
      V = Math.max(points, 1 << 20),
      I = Math.max(count, 5 << 19),
      g: any = {
        no: (this.made += 1),
        v: new Room(V),
        i: new Room(I),
        vb: [12, 4, 8].map((n) => {
          const b = gl.createBuffer();
          gl.bindBuffer(gl.ARRAY_BUFFER, b);
          gl.bufferData(gl.ARRAY_BUFFER, V * n, gl.STATIC_DRAW);
          return b;
        }),
        ib: gl.createBuffer(),
      };
    const vao = () => {
      const a = gl.createVertexArray();
      gl.bindVertexArray(a);
      [
        [3, gl.FLOAT, false],
        [4, gl.BYTE, true],
        [2, gl.FLOAT, false],
      ].forEach(([w, k, norm], l) => {
        gl.bindBuffer(gl.ARRAY_BUFFER, g.vb[l]);
        gl.enableVertexAttribArray(l);
        gl.vertexAttribPointer(l, w, k, norm, 0, 0);
      });
      gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, g.ib);
      return a;
    };
    g.vao = vao();
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, I * 4, gl.STATIC_DRAW);
    g.grass = vao();
    [3, 4, 5].forEach((l) => {
      gl.enableVertexAttribArray(l);
      gl.vertexAttribDivisor(l, 1);
    });
    gl.bindVertexArray(null);
    this.pages.push(g);
    return g;
  }
  /* The points as they came (places, then directions, then places in the picture) and the corners of the faces. */
  add(b?: any, at?: any, points?: any, count?: any) {
    const gl = this.gl;
    let g,
      v = -1,
      i = -1;
    for (g of this.pages) {
      v = g.v.take(points);
      if (v < 0) continue;
      i = g.i.take(count);
      if (i >= 0) break;
      g.v.give(v, points);
      v = -1;
    }
    if (v < 0) {
      g = this.page(points, count);
      v = g.v.take(points);
      i = g.i.take(count);
    }
    let o = at;
    [12, 4, 8].forEach((n, l) => {
      gl.bindBuffer(gl.ARRAY_BUFFER, g.vb[l]);
      gl.bufferSubData(gl.ARRAY_BUFFER, v * n, new Uint8Array(b, o, points * n));
      o += points * n;
    });
    const corners = new Uint32Array(b.slice(o, o + count * 4));
    if (v) for (let k = 0; k < count; k += 1) corners[k] += v;
    gl.bindVertexArray(null);
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, null);
    gl.bindVertexArray(g.vao);
    gl.bufferSubData(gl.ELEMENT_ARRAY_BUFFER, i * 4, corners);
    gl.bindVertexArray(null);
    return {
      g,
      v,
      i,
      points,
      count,
    };
  }
  drop(p?: any) {
    const g = p.g;
    g.v.give(p.v, p.points);
    g.i.give(p.i, p.count);
    if (g.v.empty && this.pages.length > 1) {
      const gl = this.gl;
      [...g.vb, g.ib].forEach((x) => gl.deleteBuffer(x));
      gl.deleteVertexArray(g.vao);
      gl.deleteVertexArray(g.grass);
      this.pages.splice(this.pages.indexOf(g), 1);
    }
  }
}
/* Pictures of the same size and kind lie on top of each other in one texture. */
export class Pictures {
  [key: string]: any;
  constructor(gl?: any) {
    this.gl = gl;
    this.kinds = new Map();
    this.made = 0;
    this.fb = gl.createFramebuffer();
    this.fine = gl.getExtension('EXT_texture_filter_anisotropic');
  }
  add(form?: any, w?: any, hh?: any, levels?: any) {
    const gl = this.gl,
      raw = form === gl.RGBA8,
      n = raw ? 1 + Math.floor(Math.log2(Math.max(w, hh))) : levels.length,
      key = [form, w, hh, n].join(),
      pages = this.kinds.get(key) || [],
      bytes = levels.reduce((s, l) => s + l.d.byteLength, 0) * (raw ? 1.34 : 1);
    this.kinds.set(key, pages);
    let g = pages.find((x) => x.free.length);
    if (!g) {
      const layers = Math.max(1, Math.min(256, Math.floor((pages.length ? 16e6 : 4e6) / bytes)));
      g = {
        no: (this.made += 1),
        tex: gl.createTexture(),
        layers,
        free: Array.from(
          {
            length: layers,
          },
          (_, i) => layers - 1 - i,
        ),
        pages,
      };
      gl.bindTexture(gl.TEXTURE_2D_ARRAY, g.tex);
      gl.texStorage3D(gl.TEXTURE_2D_ARRAY, n, form, w, hh, layers);
      gl.texParameteri(gl.TEXTURE_2D_ARRAY, gl.TEXTURE_MIN_FILTER, n > 1 ? gl.LINEAR_MIPMAP_LINEAR : gl.LINEAR);
      if (this.fine) gl.texParameterf(gl.TEXTURE_2D_ARRAY, this.fine.TEXTURE_MAX_ANISOTROPY_EXT, 4);
      pages.push(g);
    }
    const layer = g.free.pop();
    if (raw) {
      const x = gl.createTexture();
      gl.bindTexture(gl.TEXTURE_2D, x);
      gl.texStorage2D(gl.TEXTURE_2D, n, gl.RGBA8, w, hh);
      gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, w, hh, gl.RGBA, gl.UNSIGNED_BYTE, levels[0].d);
      gl.generateMipmap(gl.TEXTURE_2D);
      gl.bindTexture(gl.TEXTURE_2D_ARRAY, g.tex);
      gl.bindFramebuffer(gl.FRAMEBUFFER, this.fb);
      for (let i = 0; i < n; i += 1) {
        gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, x, i);
        gl.copyTexSubImage3D(gl.TEXTURE_2D_ARRAY, i, 0, 0, layer, 0, 0, Math.max(1, w >> i), Math.max(1, hh >> i));
      }
      gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      gl.deleteTexture(x);
    } else {
      gl.bindTexture(gl.TEXTURE_2D_ARRAY, g.tex);
      levels.forEach((l, i) => gl.compressedTexSubImage3D(gl.TEXTURE_2D_ARRAY, i, 0, 0, layer, l.w, l.h, 1, form, l.d));
    }
    return {
      g,
      layer,
      bytes,
    };
  }
  drop(t?: any) {
    const g = t.g;
    g.free.push(t.layer);
    if (g.free.length === g.layers) {
      this.gl.deleteTexture(g.tex);
      g.pages.splice(g.pages.indexOf(g), 1);
    }
  }
}
export class World3D extends Component<any, any> {
  static kept: any;
  [key: string]: any;
  constructor(p?: any) {
    super(p);
    const kept = World3D.kept || World3D.saved();
    this.state = {
      bad: '',
      busy: 'Opening the map',
      side: false,
      foot: false,
      above: false,
      time: 13,
      weather: 'Clear sky',
      sea: true,
      shadows: true,
      lights: true,
      grass: true,
      rooms: true,
      roads: false,
      points: false,
      solid: false,
      nav: false,
      tour: null,
      look: 0,
      detail: 1,
      speed: 60,
      sel: null,
      find: '',
      found: null,
      film: 0,
      ...kept.state,
    };
    this.cam = kept.cam || null;
    this.cells = new Map();
    this.models = new Map();
    this.pics = new Map();
    this.tiles = new Map();
    this.lamps = new Map();
    this.turf = new Map();
    this.ways = new Map();
    this.sets = new Map();
    this.skies = {};
    this.keys = new Set();
    this.queue = [];
    this.going = 0;
    this.wish = new Map();
    this.loading = 0;
    this.list = [];
    this.calls = {
      all: [],
      close: [],
    };
    this.frames = 0;
    this.clock = 0;
  }
  ref = (el?: any) => {
    this.el = el;
  };
  /* The last view, also after Nyxara was closed. */
  static saved() {
    try {
      const k = JSON.parse(localStorage.getItem('map.view') || '{}');
      return k.cam && k.cam.at.every(isFinite) ? k : {};
    } catch (e) {
      return {};
    }
  }
  componentDidMount() {
    this.alive = true;
    this.el.addEventListener('wheel', this.wheel, {
      passive: false,
    });
    window.addEventListener('keyup', this.keyUp);
    window.addEventListener('blur', this.letGo);
    this.open();
  }
  componentDidUpdate(was?: any) {
    if (was.to !== this.props.to && this.props.to && this.cam) this.visit(this.props.to);
    if (was.sets !== this.props.sets) this.stale = true;
    const A = shell.current;
    if (A.tongue && this.box) A.tongue(this.box);
  }
  componentWillUnmount() {
    this.alive = false;
    World3D.kept = {
      cam: this.cam,
      state: {
        ...this.state,
        film: 0,
        found: null,
        tour: null,
        busy: 'Opening the map',
        bad: '',
        sel: null,
      },
    };
    try {
      localStorage.setItem('map.view', JSON.stringify(World3D.kept));
    } catch (e) {
      /* it is only a comfort */
    }
    window.removeEventListener('keyup', this.keyUp);
    window.removeEventListener('blur', this.letGo);
    if (this.film) this.film.stop('', false).catch(() => {});
    const x = this.gl && this.gl.getExtension('WEBGL_lose_context');
    if (x) x.loseContext();
  }
  set = (o?: any) => {
    this.setState(o);
    this.stale = true;
  };
  async open() {
    try {
      const r = await fetch(at('live/world/world.json'));
      if (!r.ok) throw new Error('The map has not been built yet.');
      const w = (this.world = await r.json());
      if (!this.alive) return;
      this.grid = new Map(w.cells.map((c) => [c[0] + ',' + c[1] + ',' + c[2], c]));
      this.lampGrid = new Map(w.lamps.map((c) => [c[0] + ',' + c[1], c]));
      this.turfGrid = new Map((w.turf || []).map((c) => [c[0] + ',' + c[1], c]));
      this.wayGrid = new Map((w.ways || []).map((c) => [c[0] + ',' + c[1], c]));
      const sky = await fetch(at('live/world/weather.json')).then(
        (q) => (q.ok ? q.json() : []),
        () => [],
      );
      if (!this.alive) return;
      sky.forEach((x) => {
        this.skies[x.name] = x;
      });
      if (!this.skies[this.state.weather] && !W_WEATHER[this.state.weather])
        this.setState({
          weather: sky.length ? sky[0].name : 'Clear sky',
        });
      this.start();
      if (!this.cam) this.whole();
      if (this.props.to) this.visit(this.props.to);
      this.setState({
        busy: '',
      });
      this.then = performance.now();
      requestAnimationFrame(this.step);
    } catch (e) {
      if (this.alive)
        this.setState({
          bad: String(e.message || e),
          busy: '',
        });
    }
  }
  /* The whole map, seen from the south and high up. */
  whole = () => {
    const { lo, hi } = this.world,
      x = (lo[0] + hi[0]) / 2,
      y = (lo[1] + hi[1]) / 2,
      far = Math.max(400, Math.min(16000, Math.hypot(hi[0] - lo[0], hi[1] - lo[1]) * 0.55));
    this.cam = {
      at: [x, y - far * 0.75, far * 0.7],
      turn: 0,
      tilt: -0.72,
    };
    this.set({
      above: false,
      foot: false,
      speed: 400,
    });
  };
  /* Into a room the eye goes itself; everything else is seen from a little way off. */
  visit = (p?: any) => {
    if (!this.props.inside) return this.fly(p);
    this.cam = {
      at: [p[0], p[1], p[2] + 1.7],
      turn: 0,
      tilt: 0,
    };
    this.set({
      above: false,
      points: false,
      foot: false,
      speed: 6,
    });
  };
  fly = (p?: any) => {
    if (!p || p.some((v) => !isFinite(v))) return;
    this.cam = {
      at: [p[0], p[1] - 28, p[2] + 14],
      turn: 0,
      tilt: -0.4,
    };
    this.set({
      above: false,
      points: false,
      speed: 40,
    });
    this.el.focus();
  };

  /* ---- the graphics card ---- */
  start() {
    const gl = (this.gl = this.el.getContext('webgl2', {
      antialias: true,
      powerPreference: 'high-performance',
    }));
    if (!gl) throw new Error('This computer can’t show the map. Turn on hardware acceleration in Settings.');
    this.md = gl.getExtension('WEBGL_multi_draw');
    const make = (v?: any, f?: any) => {
      if (!this.md) v = v.replace('#extension GL_ANGLE_multi_draw : require\n', '').replace('from + gl_DrawID', 'from');
      const p = gl.createProgram();
      [
        [gl.VERTEX_SHADER, v],
        [gl.FRAGMENT_SHADER, f],
      ].forEach(([k, s]) => {
        const x = gl.createShader(k);
        gl.shaderSource(x, s);
        gl.compileShader(x);
        if (!gl.getShaderParameter(x, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(x));
        gl.attachShader(p, x);
      });
      gl.linkProgram(p);
      if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p));
      const u: any = {};
      for (let i = 0; i < gl.getProgramParameter(p, gl.ACTIVE_UNIFORMS); i += 1) {
        const n = gl.getActiveUniform(p, i).name;
        u[n] = gl.getUniformLocation(p, n);
      }
      return {
        p,
        u,
      };
    };
    this.P = {
      draw: make(W_VERT, W_FRAG),
      depth: make(W_VERT, W_DEPTH),
      pick: make(W_VERT, W_PICK),
      sky: make(W_SKY_V, W_SKY),
      sea: make(W_SEA_V, W_SEA),
      lamp: make(W_LAMP_V, W_LAMP),
      layer: make(W_LAYER_V, W_LAYER),
      grass: make(W_GRASS_V, W_GRASS),
      point: make(W_POINT_V, W_POINT),
    };
    this.s3 = gl.getExtension('WEBGL_compressed_texture_s3tc');
    this.b7 = gl.getExtension('EXT_texture_compression_bptc');
    this.rg = gl.getExtension('EXT_texture_compression_rgtc');
    this.an = gl.getExtension('EXT_texture_filter_anisotropic');
    this.fl = gl.getExtension('EXT_color_buffer_float');
    this.none = gl.createVertexArray();
    this.shapes = new Shapes(gl);
    this.pictures = new Pictures(gl);
    const table = () => {
      const x = gl.createTexture();
      gl.bindTexture(gl.TEXTURE_2D, x);
      [
        [gl.TEXTURE_MIN_FILTER, gl.NEAREST],
        [gl.TEXTURE_MAG_FILTER, gl.NEAREST],
      ].forEach(([k, v]) => gl.texParameteri(gl.TEXTURE_2D, k, v));
      return {
        tex: x,
        rows: 0,
      };
    };
    this.copies = table();
    this.partsOf = table();
    this.sun = {
      size: 2048,
      tex: gl.createTexture(),
      fb: gl.createFramebuffer(),
    };
    gl.bindTexture(gl.TEXTURE_2D, this.sun.tex);
    gl.texStorage2D(gl.TEXTURE_2D, 1, gl.DEPTH_COMPONENT24, 2048, 2048);
    [
      [gl.TEXTURE_MIN_FILTER, gl.LINEAR],
      [gl.TEXTURE_MAG_FILTER, gl.LINEAR],
      [gl.TEXTURE_COMPARE_MODE, gl.COMPARE_REF_TO_TEXTURE],
      [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE],
      [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE],
    ].forEach(([k, v]) => gl.texParameteri(gl.TEXTURE_2D, k, v));
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.sun.fb);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.TEXTURE_2D, this.sun.tex, 0);
    gl.drawBuffers([gl.NONE]);
    if (this.fl) {
      this.spot = {
        fb: gl.createFramebuffer(),
        tex: gl.createTexture(),
      };
      gl.bindTexture(gl.TEXTURE_2D, this.spot.tex);
      gl.texStorage2D(gl.TEXTURE_2D, 1, gl.RGBA32F, 1, 1);
      const d = gl.createRenderbuffer();
      gl.bindRenderbuffer(gl.RENDERBUFFER, d);
      gl.renderbufferStorage(gl.RENDERBUFFER, gl.DEPTH_COMPONENT24, 1, 1);
      gl.bindFramebuffer(gl.FRAMEBUFFER, this.spot.fb);
      gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, this.spot.tex, 0);
      gl.framebufferRenderbuffer(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.RENDERBUFFER, d);
    }
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.enable(gl.DEPTH_TEST);
    gl.depthFunc(gl.LEQUAL);
  }
  /* Asks for a piece, a few at a time, the nearest first. */
  want(path?: any, rank?: any, done?: any) {
    this.queue.push({
      path,
      rank,
      done,
    });
  }
  pump() {
    while (this.going < 8 && this.queue.length) {
      let k = 0;
      for (let i = 1; i < this.queue.length; i += 1) if (this.queue[i].rank < this.queue[k].rank) k = i;
      const job = this.queue.splice(k, 1)[0];
      this.going += 1;
      fetch(at('live/' + job.path))
        .then(
          (r) => (r.ok ? r.arrayBuffer() : null),
          () => null,
        )
        .then((b) => {
          this.going -= 1;
          if (this.alive) {
            try {
              job.done(b);
            } catch (e) {
              console.error('map: ' + e.message);
              job.done(null);
            }
            this.stale = true;
          }
        });
    }
  }
  model(number?: any, rank?: any) {
    let m = this.models.get(number);
    if (m) {
      m.used = this.clock;
      return m;
    }
    m = {
      parts: null,
      r: 40,
      mid: [0, 0, 0],
      used: this.clock,
      bytes: 0,
    };
    this.models.set(number, m);
    this.want('mesh/' + number, rank, (b) => {
      if (!b) {
        m.bad = true;
        m.parts = [];
        return;
      }
      const v = new DataView(b),
        n = v.getUint32(4, true),
        box = new Float32Array(b, 8, 6),
        parts = [];
      let at = 32;
      for (let i = 0; i < n; i += 1) {
        const hash = v.getBigUint64(at, true),
          points = v.getUint32(at + 8, true),
          count = v.getUint32(at + 12, true);
        at += 16;
        const p = this.shapes.add(b, at, points, count);
        p.pic = hash ? hash.toString(16).padStart(16, '0') : '';
        at += points * 24 + count * 4;
        parts.push(p);
      }
      m.parts = parts;
      m.bytes = b.byteLength;
      m.mid = [0, 1, 2].map((k) => (box[k] + box[k + 3]) / 2);
      m.r = Math.hypot(box[3] - box[0], box[4] - box[1], box[5] - box[2]) / 2;
      m.box = [...box];
      m.rr = m.r + Math.hypot(...m.mid);
    });
    return m;
  }
  /* A picture, small for what is small on the screen. It is asked for with what is nearest, again each time things are chosen. */
  pic(hash?: any, rank?: any, big?: any) {
    let t = this.pics.get(hash);
    if (!t)
      this.pics.set(
        hash,
        (t = {
          at: null,
          size: 0,
          bytes: 0,
        }),
      );
    t.used = this.clock;
    const full =
        {
          Low: 256,
          Medium: 512,
          High: 1024,
        }[this.props.quality] || 512,
      size = big ? full : 128;
    if (t.size < size && !t.asked && !t.bad) {
      const w = this.wish.get(hash);
      if (!w || w.size < size || w.rank > rank)
        this.wish.set(hash, {
          t,
          hash,
          size: Math.max(size, w ? w.size : 0),
          rank: Math.min(rank, w ? w.rank : 1e9),
        });
    }
    return t;
  }
  pictureJobs() {
    while (this.loading < 4 && this.wish.size) {
      const all = [...this.wish.values()].sort((a, b) => a.rank - b.rank),
        jobs = [];
      let room = 48;
      for (const w of all) {
        if (room <= 0) break;
        room -= w.size > 128 ? 5 : 1;
        jobs.push(w);
        this.wish.delete(w.hash);
        w.t.asked = true;
      }
      this.loading += 1;
      fetch(at('live/texs/' + jobs.map((w) => w.hash + '.' + w.size + (w.t.raw ? '.1' : '')).join('-')))
        .then(
          (r) => (r.ok ? r.arrayBuffer() : null),
          () => null,
        )
        .then((b) => {
          this.loading -= 1;
          if (!this.alive) return;
          let at = 0;
          const v = b && new DataView(b);
          jobs.forEach((w) => {
            w.t.asked = false;
            const n = v ? v.getUint32(at, true) : 0;
            at += 4;
            if (!n) {
              w.t.bad = true;
              return;
            }
            try {
              this.keep(w, b, at, n);
            } catch (e) {
              console.error('map: ' + e.message);
              w.t.bad = true;
            }
            at += (n + 3) & ~3;
          });
          this.fresh = true;
        });
    }
  }
  keep(job?: any, b?: any, at?: any, n?: any) {
    const gl = this.gl,
      t = job.t,
      v = new DataView(b),
      end = at + n,
      form = v.getUint32(at + 4, true),
      S = this.s3,
      kind = {
        0: gl.RGBA8,
        1: S && S.COMPRESSED_RGBA_S3TC_DXT1_EXT,
        2: S && S.COMPRESSED_RGBA_S3TC_DXT3_EXT,
        3: S && S.COMPRESSED_RGBA_S3TC_DXT5_EXT,
        4: this.rg && this.rg.COMPRESSED_RED_RGTC1_EXT,
        5: this.rg && this.rg.COMPRESSED_RED_GREEN_RGTC2_EXT,
        7: this.b7 && this.b7.COMPRESSED_RGBA_BPTC_UNORM_EXT,
      }[form],
      levels = [];
    at += 8;
    while (at + 12 <= end) {
      const w = v.getUint32(at, true),
        h2 = v.getUint32(at + 4, true),
        size = v.getUint32(at + 8, true);
      levels.push({
        w,
        h: h2,
        d: new Uint8Array(b, at + 12, size),
      });
      at += 12 + size;
    }
    if (form && (!kind || levels[0].w % 4 || levels[0].h % 4)) {
      t.raw = true;
      return;
    }
    const old = t.at;
    t.at = this.pictures.add(kind, levels[0].w, levels[0].h, levels);
    t.bytes = t.at.bytes;
    t.size = job.size;
    if (old) this.pictures.drop(old);
  }
  /* Which squares are near enough, for every layer. */
  squares() {
    const c = this.cam.at,
      more = this.state.detail,
      keep = new Set();
    this.world.layers.forEach(([size, reach], l) => {
      const r = Math.min(Math.max(reach * more, size / 2), 60000),
        x0 = Math.floor((c[0] - r) / size),
        x1 = Math.floor((c[0] + r) / size),
        y0 = Math.floor((c[1] - r) / size),
        y1 = Math.floor((c[1] + r) / size);
      for (let x = x0; x <= x1; x += 1)
        for (let y = y0; y <= y1; y += 1) {
          const key = l + ',' + x + ',' + y,
            cell = this.grid.get(key);
          if (!cell) continue;
          const d = Math.hypot(Math.max(x * size - c[0], 0, c[0] - (x + 1) * size), Math.max(y * size - c[1], 0, c[1] - (y + 1) * size));
          if (d > r) continue;
          keep.add(key);
          if (!this.cells.has(key)) {
            const o = {
              f: null,
              n: cell[4],
              layer: l,
            };
            this.cells.set(key, o);
            this.want('places/' + cell[3] + '/' + cell[4], d - 1e6 - l * 1e5, (b) => this.rows(o, b));
          }
        }
    });
    for (const [first, count] of this.props.sets || []) {
      const key = 'set' + first;
      keep.add(key);
      if (count && !this.cells.has(key)) {
        const o = {
          f: null,
          n: count,
          layer: 0,
        };
        this.cells.set(key, o);
        this.want('sets/' + first + '/' + count, -3e6, (b) => this.rows(o, b));
      }
    }
    for (const key of this.cells.keys()) if (!keep.has(key)) this.cells.delete(key);
    const near = (map?: any, grid?: any, size?: any, r?: any, get?: any) => {
      const on = new Set();
      for (let x = Math.floor((c[0] - r) / size); x <= Math.floor((c[0] + r) / size); x += 1)
        for (let y = Math.floor((c[1] - r) / size); y <= Math.floor((c[1] + r) / size); y += 1) {
          const key = x + ',' + y;
          if (grid && !grid.has(key)) continue;
          on.add(key);
          if (!map.has(key)) {
            const o = {
              n: 0,
            };
            map.set(key, o);
            get(o, x, y, key);
          }
        }
      for (const [key, o] of map)
        if (!on.has(key)) {
          if (o.vb) {
            this.gl.deleteBuffer(o.vb);
            this.gl.deleteVertexArray(o.vao);
          }
          map.delete(key);
        }
    };
    near(this.lamps, this.lampGrid, 512, this.state.lights ? 3000 : -1, (o, x, y, key) => {
      const g = this.lampGrid.get(key);
      this.want('lights/' + g[2] + '/' + g[3], 1e4, (b) => b && this.buffer(o, new Uint8Array(b), g[3], 20, 12));
    });
    near(this.turf, this.turfGrid, 512, this.state.grass && c[2] < 1200 && !this.state.points ? 110 * more : -1, (o, x, y, key) => {
      const g = this.turfGrid.get(key);
      this.want('turf/' + g[2] + '/' + g[3], -1e5, (a) => {
        if (!a || !g[5]) return;
        const f = new Float32Array(a),
          u = new Uint32Array(a),
          list = [];
        for (let i = 0, k = 0; i < g[3]; i += 1, k += 16)
          list.push({
            lo: [f[k], f[k + 1], f[k + 2]],
            size: [f[k + 3], f[k + 4], f[k + 5]],
            first: u[k + 6],
            n: u[k + 7],
            model: u[k + 8],
            scale: [f[k + 9], f[k + 10]],
            reach: f[k + 11],
            mid: [f[k + 12], f[k + 13]],
          });
        this.want('grass/' + g[4] + '/' + g[5], -9e4, (b) => {
          if (!b || this.turf.get(key) !== o) return;
          const gl = this.gl;
          o.vao = null;
          o.vb = gl.createBuffer();
          gl.bindVertexArray(null);
          gl.bindBuffer(gl.ARRAY_BUFFER, o.vb);
          gl.bufferData(gl.ARRAY_BUFFER, b, gl.STATIC_DRAW);
          o.list = list;
        });
      });
    });
    near(this.ways, this.wayGrid, 512, this.state.roads ? (this.state.above ? 9000 : 2500) : -1, (o, x, y, key) => {
      const g = this.wayGrid.get(key);
      this.want('roads/' + g[2] + '/' + g[3], 2e4, (b) => b && this.road(o, b, g[3]));
    });
    if (this.state.points && !this.dots && this.world.points) {
      this.dots = {
        n: 0,
      };
      this.want('points/0/' + this.world.points, -5e6, (b) => {
        if (!b) return;
        const gl = this.gl,
          o = this.dots;
        o.vao = gl.createVertexArray();
        gl.bindVertexArray(o.vao);
        gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
        gl.bufferData(gl.ARRAY_BUFFER, b, gl.STATIC_DRAW);
        gl.enableVertexAttribArray(0);
        gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 16, 0);
        gl.enableVertexAttribArray(1);
        gl.vertexAttribIPointer(1, 1, gl.UNSIGNED_INT, 16, 12);
        gl.bindVertexArray(null);
        o.n = this.world.points;
      });
      api('world_interiors')
        .then((l) => {
          if (!this.alive) return;
          const o = (this.homes = {
              n: 0,
            }),
            d = new Float32Array(l.length * 4);
          l.forEach((x, i) => d.set(x.at, i * 4));
          this.buffer(o, new Uint8Array(d.buffer), l.length, 16, 12);
          this.dirty = true;
        })
        .catch(() => {});
    }
    ['solid', 'nav'].forEach((kind) => {
      const map = this.tiles.get(kind) || new Map();
      this.tiles.set(kind, map);
      near(map, null, 512, this.state[kind] && c[2] < 1500 ? 260 : -1, (o, x, y) =>
        this.want('layer/' + kind + '/' + x + '/' + y, -2e6, (b) => {
          if (!b) return;
          const n = new DataView(b).getUint32(4, true),
            from = new Uint32Array(b, 8),
            to = new Uint32Array(n * 12);
          for (let i = 0; i < n; i += 1)
            for (let k = 0; k < 3; k += 1) {
              to[i * 12 + k * 4] = from[i * 10 + k * 3];
              to[i * 12 + k * 4 + 1] = from[i * 10 + k * 3 + 1];
              to[i * 12 + k * 4 + 2] = from[i * 10 + k * 3 + 2];
              to[i * 12 + k * 4 + 3] = from[i * 10 + 9];
            }
          if (n) this.buffer(o, to, n * 3, 16, 12);
        }),
      );
    });
  }
  /* Placements of a square, and for every run of rows its box and how far anything in it is drawn. */
  rows(o?: any, b?: any) {
    if (!b) return;
    const f = (o.f = new Float32Array(b));
    o.u = new Uint32Array(b);
    o.h = new Int16Array(b);
    o.b = new Uint8Array(b);
    o.runs = [];
    for (let i = 0; i < o.n; i += W_BLOCK) {
      const lo = [1e9, 1e9, 1e9],
        hi = [-1e9, -1e9, -1e9];
      let far = 0;
      const end = Math.min(o.n, i + W_BLOCK);
      for (let j = i; j < end; j += 1) {
        const k = j * W_STEP;
        for (let a = 0; a < 3; a += 1) {
          const v = f[k + a];
          if (v < lo[a]) lo[a] = v;
          if (v > hi[a]) hi[a] = v;
        }
        if (f[k + 7] > far) far = f[k + 7];
      }
      o.runs.push([
        i,
        end,
        (lo[0] + hi[0]) / 2,
        (lo[1] + hi[1]) / 2,
        (lo[2] + hi[2]) / 2,
        Math.hypot(hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]) / 2,
        far,
      ]);
    }
  }
  /* A stretch of road becomes a flat strip, a hand above the ground. */
  road(o?: any, b?: any, n?: any) {
    const f = new Float32Array(b),
      k = new Uint8Array(b),
      out = new ArrayBuffer(n * 96),
      v = new Float32Array(out),
      c = new Uint8Array(out);
    for (let i = 0; i < n; i += 1) {
      const p = i * 8,
        x = f[p + 3] - f[p],
        y = f[p + 4] - f[p + 1],
        l = Math.hypot(x, y) || 1,
        kind = k[i * 32 + 28],
        w = kind === 1 ? 0.5 : Math.max(1.2, f[p + 6] * 0.5),
        sx = (-y / l) * w,
        sy = (x / l) * w;
      [
        [0, 1],
        [0, -1],
        [3, 1],
        [3, 1],
        [0, -1],
        [3, -1],
      ].forEach(([e, s], j) => {
        const q = (i * 6 + j) * 4;
        v[q] = f[p + e] + sx * s;
        v[q + 1] = f[p + e + 1] + sy * s;
        v[q + 2] = f[p + e + 2] + 0.35;
        c.set(W_WAYS[kind] || W_WAYS[0], q * 4 + 12);
      });
    }
    this.buffer(o, new Uint8Array(out), n * 6, 16, 12);
  }
  buffer(o?: any, data?: any, n?: any, step?: any, colour?: any) {
    const gl = this.gl;
    if (!this.alive) return;
    o.vao = gl.createVertexArray();
    o.vb = gl.createBuffer();
    gl.bindVertexArray(o.vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, o.vb);
    gl.bufferData(gl.ARRAY_BUFFER, data, gl.STATIC_DRAW);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 3, gl.FLOAT, false, step, 0);
    gl.enableVertexAttribArray(1);
    gl.vertexAttribPointer(1, 4, gl.UNSIGNED_BYTE, true, step, colour);
    gl.bindVertexArray(null);
    o.n = n;
  }
  /* Chooses what is drawn now, and puts every copy of a model side by side. */
  choose() {
    const c = this.cam.at,
      more = this.state.detail,
      planes = this.planes,
      rooms = this.state.rooms || !!this.props.inside,
      by = new Map(),
      all = [];
    let waiting = false;
    if (this.state.points) {
      this.list = [];
      this.calls = {
        all: [],
        close: [],
      };
      this.seen = [];
      this.total = this.dots ? this.dots.n : 0;
      this.faces = 0;
      return;
    }
    for (const cell of this.cells.values()) {
      const f = cell.f,
        u = cell.u;
      if (!f) {
        if (cell.layer < 2) waiting = true;
        continue;
      }
      for (const run of cell.runs) {
        const bx = run[2] - c[0],
          by1 = run[3] - c[1],
          bz = run[4] - c[2],
          bd = Math.sqrt(bx * bx + by1 * by1 + bz * bz),
          br = run[5] + W_ROOM[cell.layer];
        if (bd - br > run[6] * more) continue;
        if (bd - br > 300) {
          let out = false;
          for (let q = 0; q < 5; q += 1) {
            const p = planes[q];
            if (p[0] * bx + p[1] * by1 + p[2] * bz + p[3] < -br - bd * 0.12) {
              out = true;
              break;
            }
          }
          if (out) continue;
        }
        for (let i = run[0], k = i * W_STEP; i < run[1]; i += 1, k += W_STEP) {
          const number = u[k + 9];
          if (number === 0xffffffff || (!rooms && cell.b[i * 52 + 49] === 3)) continue;
          const x = f[k] - c[0],
            y = f[k + 1] - c[1],
            z = f[k + 2] - c[2],
            d = Math.sqrt(x * x + y * y + z * z);
          if (d - 60 > f[k + 7] * more && cell.layer < 1) continue;
          const m = this.models.get(number),
            r = m && m.rr ? m.rr * Math.max(f[k + 5], f[k + 6]) : 60;
          if (d - r > f[k + 7] * more || r < d * 0.0022) continue;
          if (d < f[k + 8] * more && this.settled) continue;
          const near = d < 260 + r;
          let seen = true;
          if (d > r)
            for (let q = 0; q < 5; q += 1) {
              const p = planes[q];
              if (p[0] * x + p[1] * y + p[2] * z + p[3] < -r - d * 0.12) {
                seen = false;
                break;
              }
            }
          if (!seen && !near) continue;
          const shape = this.model(number, d - cell.layer * 4000 + (seen ? 0 : 3000));
          if (!shape.parts) {
            if (seen && cell.b[i * 52 + 48] % 5 === 0) waiting = true;
            continue;
          }
          if (!shape.parts.length) continue;
          let o = by.get(number);
          if (!o)
            by.set(
              number,
              (o = {
                shape,
                near: [],
                far: [],
              }),
            );
          (near ? o.near : o.far).push(cell, i);
          const away = Math.max(0, d - r);
          if (o.d === undefined || away < o.d) o.d = away;
          if (!(o.wide > r / (d + 0.01))) o.wide = r / (d + 0.01);
        }
      }
    }
    if (this.settled === waiting || this.settled === undefined) {
      this.settled = !waiting;
      this.again = true;
    }
    let total = 0;
    for (const o of by.values()) total += (o.near.length + o.far.length) / 2;
    const wide = 512,
      rows = Math.max(1, Math.ceil(total / wide)),
      out = new Float32Array(rows * wide * 12);
    this.seen = new Array(total);
    let at = 0,
      faces = 0;
    for (const o of by.values()) all.push(o);
    all.sort((a, b) => a.d - b.d);
    for (const o of all) {
      o.first = at;
      for (const list of [o.near, o.far])
        for (let q = 0; q < list.length; q += 2) {
          const cell = list[q],
            i = list[q + 1],
            k = i * W_STEP,
            h2 = i * 26 + 6,
            w = at * 12;
          out[w] = cell.f[k];
          out[w + 1] = cell.f[k + 1];
          out[w + 2] = cell.f[k + 2];
          out[w + 3] = cell.f[k + 5];
          for (let j = 0; j < 4; j += 1) out[w + 4 + j] = cell.h[h2 + j] / 32767;
          out[w + 8] = cell.f[k + 6];
          this.seen[at] = [cell, i];
          at += 1;
        }
      o.close = o.near.length / 2;
      o.count = at - o.first;
      o.level = this.seen[o.first][0].b[this.seen[o.first][1] * 52 + 48];
      for (const p of o.shape.parts) faces += (p.count / 3) * o.count;
    }
    this.table(this.copies, wide * 3, rows, out);
    this.list = all;
    this.total = total;
    this.faces = faces;
    this.sunAt = null;
    this.mark();
    this.wish.clear();
    this.blades();
    this.gather();
  }
  table(t?: any, w?: any, rows?: any, data?: any) {
    const gl = this.gl;
    gl.activeTexture(gl.TEXTURE2);
    gl.bindTexture(gl.TEXTURE_2D, t.tex);
    if (rows > t.rows || rows < t.rows / 4) {
      t.rows = Math.ceil(rows * 1.3);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA32F, w, t.rows, 0, gl.RGBA, gl.FLOAT, null);
    }
    gl.texSubImage2D(gl.TEXTURE_2D, 0, 0, 0, w, rows, gl.RGBA, gl.FLOAT, data);
    gl.activeTexture(gl.TEXTURE0);
  }
  /* Puts together what lies in the same buffers and pictures: each group is one call. */
  gather() {
    const groups = {
      all: new Map(),
      close: new Map(),
    };
    let n = 0;
    const add = (map?: any, o?: any, p?: any, copies?: any) => {
      const t = p.t && p.t.at,
        key = p.g.no * 100000 + (t ? t.g.no : 0);
      let g = map.get(key);
      if (!g)
        map.set(
          key,
          (g = {
            page: p.g,
            tex: t ? t.g.tex : null,
            rows: [],
          }),
        );
      g.rows.push(p, copies, o.first, t ? t.layer : 0, t ? 1 : 0, o.level);
      n += 1;
    };
    // nothing that stands behind the eye has to have its picture first
    for (const o of this.list)
      for (const p of o.shape.parts) {
        if (p.pic) p.t = this.pic(p.pic, o.d, o.wide > 0.12);
        add(groups.all, o, p, o.count);
        if (o.close && this.state.shadows && this.cam.at[2] < 900) add(groups.close, o, p, o.close);
      }
    const rows = Math.max(1, Math.ceil(n / 1024)),
      table = new Float32Array(rows * 4096);
    let at = 0;
    this.calls = {};
    for (const kind of ['all', 'close'])
      this.calls[kind] = [...groups[kind].values()].map((g) => {
        const c = g.rows.length / 6,
          o: any = {
            page: g.page,
            tex: g.tex,
            from: at,
            n: c,
            counts: new Int32Array(c),
            offsets: new Int32Array(c),
            copies: new Int32Array(c),
          };
        for (let i = 0, k = 0; i < c; i += 1, k += 6) {
          const p = g.rows[k];
          o.counts[i] = p.count;
          o.offsets[i] = p.i * 4;
          o.copies[i] = g.rows[k + 1];
          table.set([g.rows[k + 2], g.rows[k + 3], g.rows[k + 4], g.rows[k + 5]], at * 4);
          at += 1;
        }
        return o;
      });
    this.table(this.partsOf, 1024, rows, table);
  }
  /* Draws all groups with a program that is in use. */
  give(P?: any, calls?: any) {
    const gl = this.gl,
      u = P.u;
    gl.uniform1i(u.picture, 0);
    gl.uniform1i(u.copies, 2);
    gl.uniform1i(u.parts, 3);
    gl.activeTexture(gl.TEXTURE2);
    gl.bindTexture(gl.TEXTURE_2D, this.copies.tex);
    gl.activeTexture(gl.TEXTURE3);
    gl.bindTexture(gl.TEXTURE_2D, this.partsOf.tex);
    gl.activeTexture(gl.TEXTURE0);
    for (const c of calls) {
      gl.bindVertexArray(c.page.vao);
      gl.bindTexture(gl.TEXTURE_2D_ARRAY, c.tex);
      if (this.md) {
        gl.uniform1i(u.from, c.from);
        this.md.multiDrawElementsInstancedWEBGL(gl.TRIANGLES, c.counts, 0, gl.UNSIGNED_INT, c.offsets, 0, c.copies, 0, c.n);
      } else
        for (let i = 0; i < c.n; i += 1) {
          gl.uniform1i(u.from, c.from + i);
          gl.drawElementsInstanced(gl.TRIANGLES, c.counts[i], gl.UNSIGNED_INT, c.offsets[i], c.copies[i]);
        }
    }
  }
  /* The pieces of grass that are near enough, thinner the farther they are. */
  blades() {
    const c = this.cam.at,
      more = this.state.detail,
      out = [];
    let sum = 0;
    for (const o of this.turf.values())
      if (o.list)
        for (const g of o.list) {
          const x = g.mid[0] - c[0],
            y = g.mid[1] - c[1],
            z = g.lo[2] + g.size[2] / 2 - c[2],
            d = Math.max(0, Math.hypot(x, y, Math.max(0, Math.abs(z) - g.size[2] / 2)) - 23),
            far = Math.min(g.reach, 260) * more;
          if (d > far) continue;
          let out1 = false;
          if (d > 8)
            for (let q = 0; q < 4; q += 1) {
              const p = this.planes[q];
              if (p[0] * x + p[1] * y + p[2] * z + p[3] < -26 - g.size[2]) {
                out1 = true;
                break;
              }
            }
          if (out1) continue;
          const m = this.model(g.model, d - 2000);
          if (!m.parts || !m.parts.length) continue;
          const n = Math.max(1, Math.round(g.n * Math.min(1, 1.15 - d / far)));
          m.parts.forEach((p) => {
            if (p.pic) p.t = this.pic(p.pic, d, d < 30);
          });
          out.push({
            o,
            g,
            m,
            n,
            d,
            far,
          });
          sum += n;
        }
    out.sort((a, b) => a.d - b.d);
    let left =
      {
        Low: 4e6,
        Medium: 9e6,
        High: 2e7,
      }[this.props.quality] || 9e6;
    this.grass = out.filter((x) => {
      left -= (x.n * x.m.parts.reduce((s, p) => s + p.count, 0)) / 3;
      return left > 0;
    });
    this.total += sum;
  }
  /* Asks again for the pictures of the grass. */
  blades2() {
    (this.grass || []).forEach((x) =>
      x.m.parts.forEach((p) => {
        if (p.pic) p.t = this.pic(p.pic, x.d, x.d < 30);
      }),
    );
  }
  mark() {
    const s = this.state.sel;
    this.picked = -1;
    if (s) {
      const i = this.seen.findIndex(
        ([c, k]) =>
          c.u[k * W_STEP + 10] === s.name &&
          c.f[k * W_STEP] === s.at[0] &&
          c.f[k * W_STEP + 1] === s.at[1] &&
          c.f[k * W_STEP + 2] === s.at[2],
      );
      if (i >= 0) this.picked = i + 1;
    }
  }
  /* Gives back what has not been seen for a while once there is a lot of it. */
  tidy() {
    let sum = 0;
    for (const m of this.models.values()) sum += m.bytes;
    for (const t of this.pics.values()) sum += t.bytes;
    const most =
      {
        Low: 5e8,
        Medium: 9e8,
        High: 16e8,
      }[this.props.quality] || 9e8;
    if (sum < most) return;
    for (const [k, m] of this.models)
      if (m.parts && this.clock - m.used > 12) {
        m.parts.forEach((p) => this.shapes.drop(p));
        this.models.delete(k);
      }
    for (const [k, t] of this.pics)
      if (t.at && !t.asked && this.clock - t.used > 12) {
        this.pictures.drop(t.at);
        this.pics.delete(k);
      }
    this.stale = true;
  }

  /* ---- every picture ---- */
  step = (now?: any) => {
    if (!this.alive) return;
    requestAnimationFrame(this.step);
    const dt = Math.min(0.1, (now - this.then) / 1000);
    this.then = now;
    this.clock += dt;
    this.walk(dt);
    this.frames += 1;
    if (!this.told || now - this.told > 400) {
      this.fps = Math.round((this.frames * 1000) / (now - (this.told || now - 400)));
      this.frames = 0;
      this.told = now;
      this.say();
      this.tidy();
    }
    const c = this.cam,
      key = [...c.at, c.turn, c.tilt].join(),
      turned = key !== this.was;
    if (turned) {
      this.was = key;
      this.lens();
      this.dirty = true;
      this.late = true;
    }
    // what is drawn is chosen again a few times a second, with some room at the edges, and not for every picture
    if ((this.late || this.stale) && now - (this.chosen || 0) > Math.max(90, 4 * (this.took || 0))) {
      if (!this.axes || this.stale) this.lens();
      const moved = !this.lastAt || Math.hypot(...c.at.map((v, i) => v - this.lastAt[i])) > 12;
      if (moved) this.lastAt = [...c.at];
      if (moved || this.stale) this.squares();
      this.stale = this.late = this.fresh = false;
      const t0 = performance.now();
      this.choose();
      this.took = performance.now() - t0;
      if (this.again) {
        this.again = false;
        this.stale = true;
      }
      this.chosen = performance.now();
      this.dirty = true;
    } else if (this.fresh && now - (this.grouped || 0) > 60) {
      this.fresh = false;
      this.wish.clear();
      this.blades2();
      this.gather();
      this.grouped = performance.now();
      this.dirty = true;
    }
    this.pump();
    this.pictureJobs();
    if (this.dirty || (this.state.sea && !this.state.points) || this.film) {
      this.paint();
      this.dirty = false;
    }
  };
  walk(dt?: any) {
    const k = this.keys,
      c = this.cam,
      s = this.state;
    if (!k.size && !s.foot) return;
    const f = (k.has('KeyW') || k.has('ArrowUp') ? 1 : 0) - (k.has('KeyS') || k.has('ArrowDown') ? 1 : 0),
      r = (k.has('KeyD') || k.has('ArrowRight') ? 1 : 0) - (k.has('KeyA') || k.has('ArrowLeft') ? 1 : 0),
      u = (k.has('KeyE') || k.has('Space') ? 1 : 0) - (k.has('KeyQ') || k.has('KeyC') ? 1 : 0),
      v = (s.foot ? 5 : s.speed) * (k.has('ShiftLeft') || k.has('ShiftRight') ? (s.foot ? 2.2 : 5) : 1) * dt,
      sy = Math.sin(c.turn),
      cy = Math.cos(c.turn),
      ct = s.foot || s.above ? 1 : Math.cos(c.tilt),
      st = s.foot || s.above ? 0 : Math.sin(c.tilt);
    c.at[0] += (sy * ct * f + cy * r) * v;
    c.at[1] += (cy * ct * f - sy * r) * v;
    c.at[2] += (st * f + (s.foot ? 0 : u)) * v;
    c.at[2] = Math.max(-320, Math.min(25000, c.at[2]));
    if (s.foot && (f || r || !this.stood)) {
      const z = this.ground(),
        gap = z === null ? 0 : z + 1.75 - c.at[2],
        most = (Math.abs(gap) > 6 ? 140 : 14) * dt;
      c.at[2] += Math.max(-most, Math.min(most, gap));
      this.stood = Math.abs(gap) <= most;
    }
  }
  /* How high the ground is under the eye: one point, seen from just above. */
  ground() {
    const a = this.look1([0, 0, -1], [0, 1, 0], 2.5);
    return a && a[0] ? this.cam.at[2] + 2.5 + a[2] : null;
  }
  lens() {
    const el = this.el,
      d = Math.min(
        devicePixelRatio,
        {
          Low: 1,
          Medium: 1.25,
          High: 2,
        }[this.props.quality] || 1.25,
      ),
      w = Math.max(2, Math.round(el.clientWidth * d)),
      hh = Math.max(2, Math.round(el.clientHeight * d));
    if (el.width !== w || el.height !== hh) {
      el.width = w;
      el.height = hh;
    }
    const c = this.cam,
      ct = Math.cos(c.tilt),
      st = Math.sin(c.tilt),
      sy = Math.sin(c.turn),
      cy = Math.cos(c.turn),
      f = [sy * ct, cy * ct, st],
      r = [cy, -sy, 0],
      u = [r[1] * f[2] - r[2] * f[1], r[2] * f[0] - r[0] * f[2], r[0] * f[1] - r[1] * f[0]],
      near = Math.max(0.15, Math.min(12, Math.abs(c.at[2]) / 60)),
      far = 45000,
      t = Math.tan(0.5),
      a = w / hh;
    this.axes = {
      f,
      r,
      u,
      a,
      t,
      near,
    };
    const turn = new Float32Array([r[0], u[0], -f[0], 0, r[1], u[1], -f[1], 0, r[2], u[2], -f[2], 0, 0, 0, 0, 1]);
    this.view = M4.mul(M4.lens(1, a, near, far), turn);
    const m = this.view,
      row = (i?: any) => [m[i], m[4 + i], m[8 + i], m[12 + i]],
      w4 = row(3);
    this.planes = [
      [0, 1],
      [0, -1],
      [1, 1],
      [1, -1],
      [2, 1],
    ].map(([i, s]) => {
      const q = row(i),
        p = w4.map((v, k) => v + s * q[k]),
        l = Math.hypot(p[0], p[1], p[2]);
      return p.map((v) => v / l);
    });
  }
  day() {
    const own = this.skies[this.state.weather],
      t = this.state.time,
      i = Math.max(
        0,
        W_HOURS.findIndex((h2, k) => t >= h2[0] && t <= W_HOURS[k + 1][0]),
      ),
      a: any = W_HOURS[i],
      b: any = W_HOURS[i + 1],
      k = (t - a[0]) / (b[0] - a[0]),
      mix = (p?: any, q?: any, m?: any) => p.map((v, j) => v + (q[j] - v) * m),
      g1 = own && this.hour(own, t),
      [lit, fog, grey] = own
        ? [
            Math.max(0.2, Math.min(1.35, Math.sqrt(g1.lit))) * (1 - 0.72 * Math.max(0, own.clouds - 0.3)),
            Math.max(0.4, Math.min(12, 0.5 + 0.5 * g1.haze + g1.fog * 900)),
            Math.min(0.9, Math.max(0, own.clouds - 0.35) * 1.25),
          ]
        : W_WEATHER[this.state.weather] || W_WEATHER['Clear sky'],
      hue = (c?: any, k2?: any) => (own ? c.map((v, j) => v * (0.35 + 0.65 * Math.min(1.4, k2[j]))) : c),
      set = [1, 2, 3, 4].map((j) => mix(a[j], b[j], k)),
      dull = (c?: any) => {
        const g = (c[0] + c[1] + c[2]) / 3;
        return mix(c, [g * 0.95, g, g * 1.04], grey);
      },
      up = t > 5.6 && t < 20.4,
      angle = up ? ((t - 5.6) / 14.8) * Math.PI : (((t + 24 - 20.4) % 24) / 9.2) * Math.PI,
      sun = [Math.cos(angle) * 0.86, -0.42, Math.max(0.08, Math.sin(angle))],
      l = Math.hypot(...sun);
    return {
      mist: hue(dull(set[0]), own && g1.sky),
      high: hue(dull(set[1]), own && g1.sky),
      light: hue(
        set[2].map((v) => v * lit),
        own && g1.light,
      ),
      sky: hue(dull(set[3]), own && g1.ambient),
      glow: up
        ? hue(
            set[2].map((v) => v * lit * (own ? Math.min(1.2, g1.glow) : 1)),
            own && g1.sun,
          )
        : [0.1, 0.11, 0.14],
      sun: sun.map((v) => v / l),
      fog: 0.000045 * fog,
      night: up ? (t < 6.5 || t > 19.2 ? 0.6 : 0.06) : 1,
    };
  }
  /* A weather of the game at an hour, between the hours it gives. */
  hour(w?: any, t?: any) {
    const H = w.hours,
      n = H.length;
    let i = H.findIndex((x, k) => t >= x && t < (k + 1 < n ? H[k + 1] : 25));
    if (i < 0) i = n - 1;
    const j = (i + 1) % n,
      k = (t - H[i]) / ((j ? H[j] : 24) - H[i] || 1),
      one = (a?: any) => a[i] + (a[j] - a[i]) * k,
      all = (a?: any) => a.map(one);
    return {
      light: all(w.light),
      sun: all(w.sun),
      sky: all(w.sky),
      ambient: all(w.ambient),
      lit: one(w.lit),
      glow: one(w.glow),
      haze: one(w.haze),
      fog: one(w.fog),
    };
  }
  paint() {
    const gl = this.gl,
      P = this.P,
      s = this.state,
      D = this.day(),
      eye = this.cam.at,
      A = this.axes;
    if (gl.isContextLost()) return;
    const shade = s.shadows && s.look === 0 && eye[2] < 900 && this.list.length;
    let sunView = M4.one();
    gl.activeTexture(gl.TEXTURE0);
    // the shadows are drawn again only when something about them changed; until then they are moved along
    if (shade) {
      const f = D.sun.map((v) => -v),
        r0 = Math.hypot(f[1], f[0]) || 1,
        r = [-f[1] / r0, f[0] / r0, 0],
        u = [r[1] * f[2] - r[2] * f[1], r[2] * f[0] - r[0] * f[2], r[0] * f[1] - r[1] * f[0]],
        w = 1 / 150,
        z = 1 / 420;
      sunView = new Float32Array([
        r[0] * w,
        u[0] * w,
        f[0] * z,
        0,
        r[1] * w,
        u[1] * w,
        f[1] * z,
        0,
        r[2] * w,
        u[2] * w,
        f[2] * z,
        0,
        0,
        0,
        0,
        1,
      ]);
      const q = this.sunAt,
        key = D.sun.join();
      if (q && q.key === key && Math.hypot(eye[0] - q.eye[0], eye[1] - q.eye[1], eye[2] - q.eye[2]) < 12) {
        const e = [0, 1, 2].map((k) => eye[k] - q.eye[k]);
        [0, 1, 2].forEach((k) => {
          sunView[12 + k] = sunView[k] * e[0] + sunView[4 + k] * e[1] + sunView[8 + k] * e[2];
        });
      } else {
        this.sunAt = {
          eye: [...eye],
          key,
        };
        gl.bindFramebuffer(gl.FRAMEBUFFER, this.sun.fb);
        gl.viewport(0, 0, 2048, 2048);
        gl.clear(gl.DEPTH_BUFFER_BIT);
        gl.useProgram(P.depth.p);
        gl.uniformMatrix4fv(P.depth.u.view, false, sunView);
        gl.uniform3fv(P.depth.u.eye, eye);
        gl.enable(gl.POLYGON_OFFSET_FILL);
        gl.polygonOffset(2, 4);
        this.give(P.depth, this.calls.close);
        gl.disable(gl.POLYGON_OFFSET_FILL);
        gl.bindFramebuffer(gl.FRAMEBUFFER, null);
      }
    }
    gl.viewport(0, 0, this.el.width, this.el.height);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    gl.depthMask(false);
    gl.disable(gl.DEPTH_TEST);
    gl.useProgram(P.sky.p);
    gl.uniformMatrix3fv(P.sky.u.rays, false, [...A.r.map((v) => v * A.t * A.a), ...A.u.map((v) => v * A.t), ...A.f]);
    [
      ['sun', D.sun],
      ['mist', D.mist],
      ['high', D.high],
      ['glow', D.glow],
    ].forEach(([n, v]) => gl.uniform3fv(P.sky.u[n], v));
    gl.bindVertexArray(this.none);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    gl.enable(gl.DEPTH_TEST);
    gl.depthMask(true);
    const u = P.draw.u;
    gl.useProgram(P.draw.p);
    gl.uniformMatrix4fv(u.view, false, this.view);
    gl.uniformMatrix4fv(u.sunView, false, sunView);
    gl.uniform3fv(u.eye, eye);
    gl.uniform1i(u.picture, 0);
    gl.uniform1i(u.shade, 1);
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, this.sun.tex);
    gl.activeTexture(gl.TEXTURE0);
    [
      ['sun', D.sun],
      ['light', D.light],
      ['sky', D.sky],
      ['mist', D.mist],
    ].forEach(([n, v]) => gl.uniform3fv(u[n], v));
    gl.uniform1f(u.misty, D.fog);
    gl.uniform1f(u.dark, shade ? 1 : 0);
    gl.uniform1f(u.look, s.look);
    gl.uniform1f(u.picked, this.picked || -1);
    gl.uniform4fv(
      u['tints[0]'],
      [0, 1, 2, 3, 4, 5, 6].flatMap((l) => W_TINTS[l]),
    );
    this.give(P.draw, this.calls.all);
    if (this.grass && this.grass.length && s.grass && !s.points) {
      const G = P.grass,
        q = G.u;
      gl.useProgram(G.p);
      gl.uniformMatrix4fv(q.view, false, this.view);
      [
        ['eye', eye],
        ['sun', D.sun],
        ['light', D.light],
        ['sky', D.sky],
        ['mist', D.mist],
      ].forEach(([n, v]) => gl.uniform3fv(q[n], v));
      gl.uniform1f(q.misty, D.fog);
      gl.uniform1f(q.look, s.look);
      gl.uniform1i(q.picture, 0);
      this.grass.forEach(({ o, g, m, n, far }) => {
        if (!o.vb) return;
        gl.uniform3fv(q.lo, g.lo);
        gl.uniform3fv(q.size, g.size);
        gl.uniform2fv(q.scale, g.scale);
        gl.uniform1f(q.reach, far + 23);
        m.parts.forEach((p) => {
          gl.bindVertexArray(p.g.grass);
          gl.bindBuffer(gl.ARRAY_BUFFER, o.vb);
          const at = g.first * 12;
          gl.vertexAttribPointer(3, 3, gl.UNSIGNED_SHORT, true, 12, at);
          gl.vertexAttribPointer(5, 2, gl.UNSIGNED_BYTE, true, 12, at + 6);
          gl.vertexAttribPointer(4, 4, gl.UNSIGNED_BYTE, true, 12, at + 8);
          const t = p.t && p.t.at;
          gl.uniform1f(q.has, t ? 1 : 0);
          if (t) gl.uniform1f(q.layer, t.layer);
          gl.bindTexture(gl.TEXTURE_2D_ARRAY, t ? t.g.tex : null);
          gl.drawElementsInstanced(gl.TRIANGLES, p.count, gl.UNSIGNED_INT, p.i * 4, n);
        });
      });
    }
    if (s.points) {
      gl.clearColor(0.04, 0.05, 0.07, 1);
      gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
      gl.clearColor(0, 0, 0, 0);
      const q = P.point.u;
      gl.useProgram(P.point.p);
      gl.uniformMatrix4fv(q.view, false, this.view);
      gl.uniform3fv(q.eye, eye);
      gl.uniform1ui(q.lit, s.tour ? s.tour.m + 1 : 0);
      if (this.dots && this.dots.n) {
        gl.uniform1f(q.big, eye[2] > 2500 ? 1 : eye[2] > 600 ? 2 : 3);
        gl.bindVertexArray(this.dots.vao);
        gl.drawArrays(gl.POINTS, 0, this.dots.n);
      }
    }
    if (s.points && s.rooms && this.homes && this.homes.n) {
      gl.disable(gl.DEPTH_TEST);
      gl.enable(gl.BLEND);
      gl.blendFunc(gl.ONE, gl.ONE);
      gl.useProgram(P.lamp.p);
      gl.uniformMatrix4fv(P.lamp.u.view, false, this.view);
      gl.uniform3fv(P.lamp.u.eye, eye);
      gl.uniform1f(P.lamp.u.big, -1);
      gl.uniform1f(P.lamp.u.night, 1);
      gl.bindVertexArray(this.homes.vao);
      gl.drawArrays(gl.POINTS, 0, this.homes.n);
      gl.disable(gl.BLEND);
      gl.enable(gl.DEPTH_TEST);
    }
    if (s.sea && !s.points) {
      gl.enable(gl.BLEND);
      gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
      gl.useProgram(P.sea.p);
      gl.uniformMatrix4fv(P.sea.u.view, false, this.view);
      [
        ['eye', eye],
        ['sun', D.sun],
        ['mist', D.mist],
        ['high', D.high],
        ['glow', D.glow],
        ['light', D.light],
      ].forEach(([n, v]) => gl.uniform3fv(P.sea.u[n], v));
      gl.uniform1f(P.sea.u.misty, D.fog);
      gl.uniform1f(P.sea.u.time, this.clock % 1000);
      gl.bindVertexArray(this.none);
      gl.drawArrays(gl.TRIANGLE_STRIP, 0, 4);
      gl.disable(gl.BLEND);
    }
    gl.enable(gl.BLEND);
    gl.depthMask(false);
    ['solid', 'nav'].forEach((kind) => {
      if (!s[kind]) return;
      gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
      gl.useProgram(P.layer.p);
      gl.uniformMatrix4fv(P.layer.u.view, false, this.view);
      gl.uniform3fv(P.layer.u.eye, eye);
      gl.enable(gl.POLYGON_OFFSET_FILL);
      gl.polygonOffset(-2, -4);
      for (const o of (this.tiles.get(kind) || new Map()).values())
        if (o.n) {
          gl.bindVertexArray(o.vao);
          gl.drawArrays(gl.TRIANGLES, 0, o.n);
        }
      gl.disable(gl.POLYGON_OFFSET_FILL);
    });
    if (s.roads) {
      gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
      gl.useProgram(P.layer.p);
      gl.uniformMatrix4fv(P.layer.u.view, false, this.view);
      gl.uniform3fv(P.layer.u.eye, eye);
      for (const o of this.ways.values())
        if (o.n) {
          gl.bindVertexArray(o.vao);
          gl.drawArrays(gl.TRIANGLES, 0, o.n);
        }
    }
    if (s.lights && !s.points) {
      gl.blendFunc(gl.ONE, gl.ONE);
      gl.useProgram(P.lamp.p);
      gl.uniformMatrix4fv(P.lamp.u.view, false, this.view);
      gl.uniform3fv(P.lamp.u.eye, eye);
      gl.uniform1f(P.lamp.u.big, this.el.height);
      gl.uniform1f(P.lamp.u.night, D.night);
      for (const o of this.lamps.values())
        if (o.n) {
          gl.bindVertexArray(o.vao);
          gl.drawArrays(gl.POINTS, 0, o.n);
        }
    }
    gl.disable(gl.BLEND);
    gl.depthMask(true);
    gl.bindVertexArray(null);
  }
  /* One point in a direction from the eye: [number of the part, how far, how much higher or lower]. */
  look1(dir?: any, up?: any, above?: any) {
    if (!this.spot || !this.list.length) return null;
    const gl = this.gl,
      P = this.P.pick,
      x = (a?: any, b?: any) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]],
      u1 = (a?: any) => {
        const l = Math.hypot(...a) || 1;
        return a.map((v) => v / l);
      },
      f = u1(dir),
      r = u1(x(f, up)),
      u = x(r, f),
      turn = new Float32Array([r[0], u[0], -f[0], 0, r[1], u[1], -f[1], 0, r[2], u[2], -f[2], 0, 0, 0, 0, 1]),
      eye = [this.cam.at[0], this.cam.at[1], this.cam.at[2] + (above || 0)];
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.spot.fb);
    gl.viewport(0, 0, 1, 1);
    gl.clearBufferfv(gl.COLOR, 0, [0, 0, 0, 0]);
    gl.clear(gl.DEPTH_BUFFER_BIT);
    gl.useProgram(P.p);
    gl.uniformMatrix4fv(P.u.view, false, M4.mul(M4.lens(0.0012, 1, 0.1, 45000), turn));
    gl.uniform3fv(P.u.eye, eye);
    this.give(P, this.calls.all);
    const out = new Float32Array(4);
    gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.FLOAT, out);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
    gl.bindVertexArray(null);
    this.dirty = true;
    return out;
  }
  choosePart(e?: any) {
    const b = this.el.getBoundingClientRect(),
      A = this.axes,
      px = ((e.clientX - b.left) / b.width) * 2 - 1,
      py = 1 - ((e.clientY - b.top) / b.height) * 2,
      dir = [0, 1, 2].map((i) => A.f[i] + A.r[i] * px * A.t * A.a + A.u[i] * py * A.t),
      hit = this.look1(dir, Math.abs(A.f[2]) > 0.95 ? A.u : [0, 0, 1]);
    if (!hit || !hit[0] || !this.seen[hit[0] - 1]) {
      this.setState(
        {
          sel: null,
        },
        () => {
          this.mark();
          this.dirty = true;
        },
      );
      return;
    }
    const [cell, i] = this.seen[hit[0] - 1],
      k = i * W_STEP,
      f = cell.f,
      u = cell.u,
      sel = {
        at: [f[k], f[k + 1], f[k + 2]],
        name: u[k + 10],
        model: u[k + 9],
        level: cell.b[i * 52 + 48],
        kind: cell.b[i * 52 + 49],
        reach: f[k + 7],
        far: hit[1],
        info: null,
      };
    this.setState(
      {
        sel,
      },
      () => {
        this.mark();
        this.dirty = true;
      },
    );
    api('world_part', sel.model, sel.name, u[k + 11])
      .then((info) =>
        this.setState((s) =>
          s.sel && s.sel.name === sel.name && s.sel.at === sel.at
            ? {
                sel: {
                  ...s.sel,
                  info,
                },
              }
            : {},
        ),
      )
      .catch(shell.current.wrong);
  }

  /* ---- hands ---- */
  down = (e?: any) => {
    this.el.focus();
    this.el.setPointerCapture(e.pointerId);
    this.hold = [e.clientX, e.clientY, 0];
  };
  move = (e?: any) => {
    const g = this.hold;
    if (!g || !this.cam) return;
    const dx = e.clientX - g[0],
      dy = e.clientY - g[1];
    g[2] += Math.abs(dx) + Math.abs(dy);
    g[0] = e.clientX;
    g[1] = e.clientY;
    if (g[2] < 4) return;
    const c = this.cam;
    if (this.state.above) {
      const k = (c.at[2] * 2 * Math.tan(0.5)) / this.el.clientHeight;
      c.at[0] += (dy * Math.sin(c.turn) - dx * Math.cos(c.turn)) * k;
      c.at[1] += (dy * Math.cos(c.turn) + dx * Math.sin(c.turn)) * k;
    } else {
      c.turn -= dx * 0.0032;
      c.tilt = Math.max(-1.55, Math.min(1.55, c.tilt + dy * 0.0032));
    }
  };
  up = (e?: any) => {
    const g = this.hold;
    this.hold = null;
    if (g && g[2] < 4 && e.button === 0 && this.cam) this.choosePart(e);
  };
  wheel = (e?: any) => {
    e.preventDefault();
    e.stopPropagation();
    if (!this.cam) return;
    const c = this.cam;
    if (this.state.above) {
      const was = c.at[2],
        z = Math.max(20, Math.min(22000, was * Math.exp(e.deltaY * 0.0011))),
        b = this.el.getBoundingClientRect(),
        k = (2 * Math.tan(0.5) * (was - z)) / b.height,
        x = (e.clientX - b.left - b.width / 2) * k,
        y = (b.top + b.height / 2 - e.clientY) * k,
        sy = Math.sin(c.turn),
        cy = Math.cos(c.turn);
      c.at[0] += x * cy + y * sy;
      c.at[1] += y * cy - x * sy;
      c.at[2] = z;
      return;
    }
    this.setState((s) => ({
      speed: Math.max(2, Math.min(3000, e.deltaY < 0 ? Math.ceil(s.speed * 1.18) : Math.floor(s.speed * 0.85))),
    }));
  };
  /* Keys are told by where they are, so W A S D is Z Q S D on a French keyboard. */
  keyDown = (e?: any) => {
    const k = e.code;
    if (e.altKey || e.ctrlKey) return;
    if (
      [
        'KeyW',
        'KeyA',
        'KeyS',
        'KeyD',
        'KeyQ',
        'KeyE',
        'KeyC',
        'Space',
        'ShiftLeft',
        'ShiftRight',
        'ArrowUp',
        'ArrowDown',
        'ArrowLeft',
        'ArrowRight',
      ].includes(k)
    ) {
      this.keys.add(k);
      e.preventDefault();
      e.stopPropagation();
    }
  };
  keyUp = (e?: any) => this.keys.delete(e.code);
  letGo = () => this.keys.clear();
  say() {
    const c = this.cam;
    if (!this.hud || !c) return;
    const n = ['N', 'NE', 'E', 'SE', 'S', 'SW', 'W', 'NW'][Math.round((((c.turn % 6.2832) + 6.2832) % 6.2832) / 0.7854) % 8],
      left = this.queue.length + this.going;
    this.hud.textContent =
      n +
      '   ' +
      c.at.map((v) => v.toFixed(1)).join(', ') +
      '   ' +
      (this.total || 0).toLocaleString('en') +
      ' / ' +
      (this.faces || 0).toLocaleString('en') +
      '   ' +
      (this.fps || 0) +
      ' fps   ' +
      this.cells.size +
      ' cells   ' +
      this.state.speed +
      ' m/s' +
      (left > 1 ? '   +' + left : '');
    if (this.film && this.state.film !== this.film.seconds + 1)
      this.setState({
        film: this.film.seconds + 1,
      });
  }

  /* ---- saving ---- */
  shot = () => {
    const A = shell.current;
    this.lens();
    this.paint();
    const data = this.el.toDataURL('image/png').split(',')[1];
    A.do('save_picture', 'Map', data)
      .then(A.saved)
      .catch(() => {});
  };
  record = () => {
    const A = shell.current;
    if (this.film) {
      const f = this.film;
      this.film = null;
      this.setState({
        film: 0,
      });
      return f.stop('Map').then(A.saved).catch(A.wrong);
    }
    Film.start(this.el, () => {
      this.dirty = true;
    })
      .then((f) => {
        if (!this.alive) return f.stop('', false);
        this.film = f;
        this.setState({
          film: 1,
        });
      })
      .catch(A.wrong);
  };
  seek = (text?: any) => {
    this.setState({
      find: text,
    });
    clearTimeout(this.ft);
    const at = text
      .split(/[\s,;]+/)
      .filter(Boolean)
      .map(Number);
    if (at.length >= 2 && at.every(isFinite))
      return this.setState({
        found: [
          {
            at: [at[0], at[1], at[2] === undefined ? 60 : at[2]],
            n: '',
          },
        ],
      });
    this.ft = setTimeout(() => {
      if (text.trim().length < 2)
        return this.setState({
          found: null,
        });
      api('world_find', text)
        .then(
          (found) =>
            this.state.find === text &&
            this.setState({
              found,
            }),
        )
        .catch(() => {});
    }, 250);
  };

  /* Every place where a model stands, one after the other. */
  tour = (f?: any) => {
    this.setState({
      found: null,
    });
    if (f.m === undefined) return this.fly(f.at);
    if (!this.state.points) this.fly(f.at);
    api('world_places', f.m)
      .then((list) => {
        if (!this.alive || !list.length) return;
        this.setState({
          tour: {
            m: f.m,
            n: f.n,
            list,
            i: 0,
          },
        });
        if (!this.state.points) this.fly(list[0]);
        this.dirty = true;
      })
      .catch(shell.current.wrong);
  };
  next = (d?: any) => {
    const t = this.state.tour,
      i = (t.i + d + t.list.length) % t.list.length;
    this.setState({
      tour: {
        ...t,
        i,
      },
    });
    if (this.state.above) {
      const c = this.cam;
      c.at[0] = t.list[i][0];
      c.at[1] = t.list[i][1];
      c.at[2] = Math.min(c.at[2], t.list[i][2] + 400);
      this.dirty = true;
    } else this.fly(t.list[i]);
  };
  render() {
    const s = this.state,
      A = shell.current,
      btn = (t?: any, on?: any, go?: any, o?: any) => (
        <button
          key={t}
          className={'wb' + (on ? ' on' : '')}
          type="button"
          aria-pressed={on === undefined ? undefined : !!on}
          onClick={go}
          {...o}
        >
          {t}
        </button>
      ),
      flip = (k?: any) => () =>
        this.set((x) => ({
          [k]: !x[k],
        })),
      check = (t?: any, k?: any) => (
        <label key={k} className="wc">
          <input type="checkbox" checked={s[k]} onChange={flip(k)} />
          <span>{t}</span>
        </label>
      ),
      slide = (t?: any, k?: any, lo?: any, hi?: any, step?: any, show?: any) => (
        <label key={k} className="wr">
          <span>{t}</span>
          <input
            type="range"
            min={lo}
            max={hi}
            step={step}
            value={s[k]}
            onChange={(e) =>
              this.set({
                [k]: +e.target.value,
              })
            }
          />
          <span className="mono" data-nt={1}>
            {show(s[k])}
          </span>
        </label>
      );
    const sel = s.sel,
      info = sel && sel.info,
      row = info && info.row,
      w = this.world,
      line = (t?: any, v?: any, nt?: any) => (
        <div key={t} className="wl">
          <span>{t}</span>
          <span
            {...(nt === false
              ? null
              : {
                  'data-nt': 1,
                  className: 'mono',
                })}
          >
            {v}
          </span>
        </div>
      ),
      act = (t?: any, go?: any, off?: any) => (
        <button key={t} className="wb" type="button" disabled={!!off} onClick={go}>
          {t}
        </button>
      );
    const toggleAbove = () => {
      const c = this.cam;
      if (!c) return;
      if (s.above) c.tilt = -0.7;
      else {
        const f = this.axes.f,
          go = f[2] < -0.1 ? Math.min(20000, c.at[2] / -f[2]) : 0;
        c.at[0] += f[0] * go;
        c.at[1] += f[1] * go;
        c.tilt = -1.5533;
        c.turn = 0;
        c.at[2] = Math.max(300, c.at[2]);
      }
      this.set({
        above: !s.above,
        foot: false,
      });
    };
    return (
      <div
        className="world"
        ref={(el) => {
          this.box = el;
        }}
      >
        <canvas
          ref={this.ref}
          tabIndex={0}
          aria-label="Map of the game. Use W, A, S and D to fly, and drag to look around."
          onPointerDown={this.down}
          onPointerMove={this.move}
          onPointerUp={this.up}
          onPointerCancel={() => {
            this.hold = null;
          }}
          onContextMenu={(e) => e.preventDefault()}
          onKeyDown={this.keyDown}
        />
        {(s.busy || s.bad) && <div className="wmsg">{s.bad || s.busy}</div>}
        {!s.busy && !s.bad && (
          <div className="wt">
            {btn('Whole map', undefined, this.whole)}
            {btn('From above', s.above && !s.points, () => {
              if (s.points)
                return this.set({
                  points: false,
                });
              toggleAbove();
            })}
            {btn('Points', s.points, () => {
              if (s.points)
                return this.set({
                  points: false,
                });
              if (!s.above) toggleAbove();
              this.set({
                points: true,
                above: true,
              });
            })}
            {s.above &&
              btn('3D here', undefined, () => {
                const c = this.cam;
                this.fly([c.at[0], c.at[1], Math.min(120, c.at[2])]);
              })}
            {btn('On foot', s.foot, () => {
              this.stood = false;
              this.set({
                foot: !s.foot,
                above: false,
                points: false,
              });
              this.el.focus();
            })}
            <div className="wf">
              <input
                type="text"
                value={s.find}
                placeholder="Find a model, or go to x, y, z"
                aria-label="Find a model, or go to x, y, z"
                onChange={(e) => this.seek(e.target.value)}
                onKeyDown={(e) => {
                  e.stopPropagation();
                  if (e.key === 'Enter' && s.found && s.found[0]) this.tour(s.found[0]);
                  if (e.key === 'Escape')
                    this.setState({
                      found: null,
                    });
                }}
              />
              {s.found && (
                <div className="wo sc">
                  <div>
                    {s.found.length ? (
                      s.found.map((f, i) => (
                        <button key={i} className="rw" type="button" onClick={() => this.tour(f)}>
                          {f.n ? <span data-nt={1}>{f.n}</span> : <span>Go there</span>}
                          <span className="mono" data-nt={1}>
                            {f.n ? f.count.toLocaleString('en') + ' ×' : f.at.join(', ')}
                          </span>
                        </button>
                      ))
                    ) : (
                      <p>No model on the map has that name.</p>
                    )}
                  </div>
                </div>
              )}
            </div>
            {s.tour && (
              <div className="wn2">
                <span className="mono" data-nt={1}>
                  {s.tour.n}
                </span>
                {btn('Previous', undefined, () => this.next(-1))}
                <span className="mono" data-nt={1}>
                  {(s.tour.i + 1).toLocaleString('en') + ' / ' + s.tour.list.length.toLocaleString('en')}
                </span>
                {btn('Next', undefined, () => this.next(1))}
                {btn(
                  '×',
                  undefined,
                  () => {
                    this.setState({
                      tour: null,
                    });
                    this.dirty = true;
                  },
                  {
                    'aria-label': 'Close',
                  },
                )}
              </div>
            )}
            <span className="flex-1" />
            {btn('Picture', undefined, this.shot)}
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
            {this.props.flat && btn('Map files', undefined, this.props.flat)}
            {btn('Scene', s.side, () =>
              this.setState({
                side: !s.side,
              }),
            )}
          </div>
        )}
        {s.side && !s.busy && (
          <div className="wp sc" onPointerDown={(e) => e.stopPropagation()}>
            <div>
              <h3>Time</h3>
              {slide('Hour', 'time', 0, 24, 0.25, (v) => clockOf(Math.min(23.99, v) * 60))}
              <div className="wg">
                {W_TIMES.map(([t, v]) =>
                  btn(t, s.time === v, () =>
                    this.set({
                      time: v,
                    }),
                  ),
                )}
              </div>
              <h3>Weather</h3>
              <div className="wg">
                {(Object.keys(this.skies).length
                  ? Object.keys(this.skies).map((k) => [k, W_NAMES[k] || k])
                  : Object.keys(W_WEATHER).map((k) => [k, k])
                ).map(([k, t]) =>
                  btn(
                    t,
                    s.weather === k,
                    () =>
                      this.set({
                        weather: k,
                      }),
                    {
                      key: k,
                    },
                  ),
                )}
              </div>
              <h3>Show</h3>
              {check('Sea', 'sea')}
              {check('Shadows', 'shadows')}
              {check('Grass', 'grass')}
              {check('Inside buildings', 'rooms')}
              {check('Roads and paths', 'roads')}
              {s.roads && (
                <p className="wy">
                  {W_WAYS.map((c, i) => (
                    <span key={i}>
                      <i
                        style={{
                          background: 'rgb(' + c.slice(0, 3).join() + ')',
                        }}
                      />
                      {['Roads', 'Footpaths', 'Boat routes'][i]}
                    </span>
                  ))}
                </p>
              )}
              {check('Lights', 'lights')}
              {check('Collision', 'solid')}
              {check('Navigation mesh', 'nav')}
              <h3>Surfaces</h3>
              <div className="wg">
                {W_LOOKS.map((t, i) =>
                  btn(t, s.look === i, () =>
                    this.set({
                      look: i,
                    }),
                  ),
                )}
              </div>
              <h3>Movement</h3>
              {slide('Detail', 'detail', 0.5, 3, 0.1, (v) => v.toFixed(1) + '×')}
              {slide('Speed', 'speed', 2, 1500, 1, (v) => v + ' m/s')}
            </div>
          </div>
        )}
        {sel && (
          <div className="ws">
            <div className="wh">
              <h2 className="mono" data-nt={1}>
                {info ? info.n : '…'}
              </h2>
              <button
                className="wb"
                type="button"
                aria-label="Close"
                onClick={() =>
                  this.setState(
                    {
                      sel: null,
                    },
                    () => {
                      this.mark();
                      this.dirty = true;
                    },
                  )
                }
              >
                ×
              </button>
            </div>
            {line('Position', sel.at.map((v) => v.toFixed(2)).join(', '))}
            {line('Shown as', W_LEVELS[sel.level] || 'Full detail', false)}
            {line('Distance', sel.far.toFixed(1) + ' m')}
            {line('Drawn up to', Math.round(sel.reach) + ' m')}
            {info && line('Number', info.number)}
            {row && line('Size', row.s)}
            {info && info.path && line('Model', info.path)}
            {info && info.map && line('Placed by', info.map)}
            <div className="wg">
              {act('Find model', () => row && this.props.show(row), !row)}
              {act(
                'Save texture',
                () =>
                  A.do('rpf_save_textures', row.path, 'png')
                    .then(A.saved)
                    .catch(() => {}),
                !row,
              )}
              {act(
                'Save raw',
                () =>
                  A.do('rpf_export', row.path, true)
                    .then(A.saved)
                    .catch(() => {}),
                !row,
              )}
              {act(
                'Export model',
                () =>
                  A.do('rpf_export', row.path, false)
                    .then(A.saved)
                    .catch(() => {}),
                !row,
              )}
              {act('Copy position', () => A.copy(sel.at.map((v) => v.toFixed(3)).join(', '), 'Copied'))}
              {act('3D around', () => this.fly(sel.at))}
            </div>
          </div>
        )}
        {!s.busy && !s.bad && (
          <div
            className="wb2 mono"
            data-nt={1}
            ref={(el) => {
              this.hud = el;
            }}
          />
        )}
        {!s.busy && !s.bad && (
          <div className="wk">
            W A S D to fly, Space and C for up and down, Shift for faster. The wheel sets the speed. Drag to look, click a part to see what
            it is.{w && w.missing ? <span>{' ' + w.missing.toLocaleString('en') + ' placements have no model of their own.'}</span> : null}
          </div>
        )}
      </div>
    );
  }
}
