import { Component } from 'react';
import { at } from '../lib/api';
import { shell } from '../lib/shell';
import { Film, clockOf } from './film';

/* Shows a model (.glb) that the engine made from the game's own file: drag to turn, right-drag to move, wheel to come closer. */
export const M4 = {
  mul: (a, b) => {
    const o = new Float32Array(16);
    for (let c = 0; c < 4; c += 1)
      for (let r = 0; r < 4; r += 1) {
        let v = 0;
        for (let k = 0; k < 4; k += 1) v += a[k * 4 + r] * b[c * 4 + k];
        o[c * 4 + r] = v;
      }
    return o;
  },
  one: () => new Float32Array([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]),
  node: (n) => {
    if (n.matrix) return new Float32Array(n.matrix);
    const [x, y, z, w] = n.rotation || [0, 0, 0, 1],
      [a, b, c] = n.scale || [1, 1, 1],
      t = n.translation || [0, 0, 0];
    return new Float32Array([
      (1 - 2 * (y * y + z * z)) * a,
      2 * (x * y + z * w) * a,
      2 * (x * z - y * w) * a,
      0,
      2 * (x * y - z * w) * b,
      (1 - 2 * (x * x + z * z)) * b,
      2 * (y * z + x * w) * b,
      0,
      2 * (x * z + y * w) * c,
      2 * (y * z - x * w) * c,
      (1 - 2 * (x * x + y * y)) * c,
      0,
      t[0],
      t[1],
      t[2],
      1,
    ]);
  },
  look: (eye, at) => {
    const s = (a?: any, b?: any) => [a[0] - b[0], a[1] - b[1], a[2] - b[2]],
      u = (a?: any) => {
        const l = Math.hypot(...a) || 1;
        return a.map((v) => v / l);
      },
      x = (a?: any, b?: any) => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]],
      d = (a?: any, b?: any) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2],
      f = u(s(eye, at)),
      r = u(x([0, 1, 0], f)),
      q = x(f, r);
    return new Float32Array([r[0], q[0], f[0], 0, r[1], q[1], f[1], 0, r[2], q[2], f[2], 0, -d(r, eye), -d(q, eye), -d(f, eye), 1]);
  },
  lens: (angle, shape, near, far) => {
    const f = 1 / Math.tan(angle / 2);
    return new Float32Array([
      f / shape,
      0,
      0,
      0,
      0,
      f,
      0,
      0,
      0,
      0,
      (far + near) / (near - far),
      -1,
      0,
      0,
      (2 * far * near) / (near - far),
      0,
    ]);
  },
  /* The way back from a place without a size: how a camera there sees the world. */
  back: (m) =>
    new Float32Array([
      m[0],
      m[4],
      m[8],
      0,
      m[1],
      m[5],
      m[9],
      0,
      m[2],
      m[6],
      m[10],
      0,
      -(m[0] * m[12] + m[1] * m[13] + m[2] * m[14]),
      -(m[4] * m[12] + m[5] * m[13] + m[6] * m[14]),
      -(m[8] * m[12] + m[9] * m[13] + m[10] * m[14]),
      1,
    ]),
  at: (m, p) => [
    m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12],
    m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13],
    m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14],
  ],
};
/* The parts of a .glb file. Everything is checked against the size of the file, because the file comes from outside. */
export const readGlb = (buffer?: any) => {
  const v = new DataView(buffer);
  if (buffer.byteLength < 20 || v.getUint32(0, true) !== 0x46546c67) throw new Error('This is not a model file.');
  let at = 12,
    json = null,
    bin = null;
  while (at + 8 <= buffer.byteLength) {
    const n = v.getUint32(at, true),
      k = v.getUint32(at + 4, true);
    at += 8;
    if (at + n > buffer.byteLength) break;
    if (k === 0x4e4f534a) json = JSON.parse(new TextDecoder().decode(new Uint8Array(buffer, at, n)));
    else if (k === 0x004e4942) bin = new Uint8Array(buffer, at, n);
    at += n;
  }
  if (!json || !bin) throw new Error('This model has no contents.');
  const KIND: any = {
      5120: [Int8Array, 1],
      5121: [Uint8Array, 1],
      5122: [Int16Array, 2],
      5123: [Uint16Array, 2],
      5125: [Uint32Array, 4],
      5126: [Float32Array, 4],
    },
    WIDE: any = {
      SCALAR: 1,
      VEC2: 2,
      VEC3: 3,
      VEC4: 4,
      MAT4: 16,
    },
    MOST: any = {
      5120: 127,
      5121: 255,
      5122: 32767,
      5123: 65535,
    };
  const get = (i?: any, floats?: any) => {
    const a = json.accessors[i],
      w = WIDE[a.type],
      [T, size] = KIND[a.componentType],
      view = json.bufferViews[a.bufferView],
      start = (view.byteOffset || 0) + (a.byteOffset || 0),
      step = view.byteStride || w * size;
    if (a.count > 4e6 || start + step * (a.count - 1) + w * size > bin.length) throw new Error('This model is damaged.');
    const out = floats ? new Float32Array(a.count * w) : new Uint32Array(a.count * w),
      d = new DataView(bin.buffer, bin.byteOffset + start),
      read = {
        5120: 'getInt8',
        5121: 'getUint8',
        5122: 'getInt16',
        5123: 'getUint16',
        5125: 'getUint32',
        5126: 'getFloat32',
      }[a.componentType],
      by = floats && a.normalized ? MOST[a.componentType] || 1 : 1;
    for (let k = 0; k < a.count; k += 1) for (let c = 0; c < w; c += 1) out[k * w + c] = d[read](k * step + c * size, true) / by;
    return {
      data: out,
      w,
    };
  };
  /* A body: its bones in the order the vertices count them, each with its parent, its own place and the way back to the bone. */
  /* Some animals name a bone before the one it hangs on: `order` has every bone after its own. */
  const inOrder = (bones?: any) => {
    const order = [],
      seen = new Set();
    const add = (i?: any) => {
      if (i < 0 || seen.has(i)) return;
      seen.add(i);
      add(bones[i].up);
      order.push(i);
    };
    bones.forEach((_b, i) => add(i));
    return {
      bones,
      order,
    };
  };
  const skins = (json.skins || []).map((k) => {
    const parent = new Map();
    json.nodes.forEach((n, i) => (n.children || []).forEach((c) => parent.set(c, i)));
    const slot = new Map(k.joints.map((j, i) => [j, i])),
      back = get(k.inverseBindMatrices, true).data;
    return inOrder(
      k.joints.map((j, i) => {
        const n = json.nodes[j],
          up = parent.get(j);
        return {
          id: n.extras && n.extras.bone,
          up: slot.has(up) ? slot.get(up) : -1,
          t: n.translation || [0, 0, 0],
          r: n.rotation || [0, 0, 0, 1],
          s: n.scale || [1, 1, 1],
          back: back.subarray(i * 16, i * 16 + 16),
        };
      }),
    );
  });
  const extra = (p?: any, name?: any) => (p.attributes[name] !== undefined ? get(p.attributes[name], true).data : null);
  /* Normals of other programs lean up the picture, those of the game down. Files that Nyxara makes for this window have the game's,
     and so do those that it saved before it wrote `up` into them. */
  const upright = !/^nyxara /.test(json.asset?.generator) || json.asset.extras?.normals === 'up';
  /* A picture with its size, which a PNG file has at its start. Parts with the same picture get the same one. */
  const pictures = new Map(),
    of = (x?: any) => {
      const s = x && json.textures[x.index],
        g = s && json.images[s.source];
      if (!g || g.bufferView === undefined) return null;
      if (!pictures.has(g)) {
        const b = json.bufferViews[g.bufferView],
          all = bin.subarray(b.byteOffset || 0, (b.byteOffset || 0) + b.byteLength),
          d = new DataView(all.buffer, all.byteOffset, all.byteLength),
          png = all.byteLength > 24 && d.getUint32(0) === 0x89504e47;
        pictures.set(g, {
          file: new Blob([all], {
            type: g.mimeType || 'image/png',
          }),
          w: png ? d.getUint32(16) : 1024,
          h: png ? d.getUint32(20) : 1024,
        });
      }
      return pictures.get(g);
    };
  const parts = [],
    walk = (i?: any, up?: any, depth?: any) => {
      const n = json.nodes[i];
      if (!n || depth > 60) return;
      const m = M4.mul(up, M4.node(n));
      if (n.mesh !== undefined)
        json.meshes[n.mesh].primitives.forEach((p, k) => {
          if ((p.mode === undefined ? 4 : p.mode) !== 4 || p.attributes.POSITION === undefined) return;
          const mat = (json.materials && json.materials[p.material]) || {},
            pbr = mat.pbrMetallicRoughness || {};
          parts.push({
            hue: extra(p, 'COLOR_0'),
            shine: of(pbr.metallicRoughnessTexture),
            bump: of(mat.normalTexture),
            upright,
            cut: mat.alphaMode === 'MASK' ? (mat.alphaCutoff ?? 0.5) : mat.alphaMode === 'BLEND' ? 0.004 : 0,
            sheer: mat.alphaMode === 'BLEND',
            // lettering and the like lies on another surface, in the same place as that
            laid: !!mat.extras?.nyxara?.laid,
            skin: n.skin !== undefined && p.attributes.JOINTS_0 !== undefined ? skins[n.skin] : null,
            j0: extra(p, 'JOINTS_0'),
            w0: extra(p, 'WEIGHTS_0'),
            j1: extra(p, 'JOINTS_1'),
            w1: extra(p, 'WEIGHTS_1'),
            matter:
              pbr.metallicRoughnessTexture || (!pbr.metallicFactor && pbr.roughnessFactor === 0.8)
                ? null
                : [pbr.metallicFactor === undefined ? 1 : pbr.metallicFactor, pbr.roughnessFactor === undefined ? 1 : pbr.roughnessFactor],
            name: n.name || json.meshes[n.mesh].name || 'Part ' + (parts.length + 1),
            sub: k,
            shader: +(/_shader(\d+)/.exec(mat.name || '')?.[1] ?? -1),
            m,
            place: get(p.attributes.POSITION, true).data,
            normal: p.attributes.NORMAL !== undefined ? get(p.attributes.NORMAL, true).data : null,
            uv: p.attributes.TEXCOORD_0 !== undefined ? get(p.attributes.TEXCOORD_0, true).data : null,
            glow: mat.extras?.nyxara?.glow,
            uv1: mat.extras?.nyxara?.glow ? extra(p, 'TEXCOORD_1') : null,
            index: p.indices !== undefined ? get(p.indices, false).data : null,
            paint: (pbr.baseColorFactor || [1, 1, 1, 1]).map((x, k) => (k < 3 ? Math.max(x, 0) ** (1 / 2.2) : x)),
            img: of(pbr.baseColorTexture),
          });
        });
      (n.children || []).forEach((c) => walk(c, m, depth + 1));
    };
  const scene = (json.scenes || [])[json.scene || 0];
  if (!json.nodes)
    json.nodes = (json.meshes || []).map((m, mesh) => ({
      mesh,
      name: m.name,
    }));
  (scene && scene.nodes ? scene.nodes : json.nodes.map((_, i) => i)).forEach((i) => walk(i, M4.one(), 0));
  return parts;
};
/* Bones lie in a small picture, three texels (the rows of a matrix) for each. */
export const V_SHADER =
  'precision highp float;attribute vec3 place;attribute vec3 normal;attribute vec2 uv;attribute vec4 j0;attribute vec4 w0;attribute vec4 j1;attribute vec4 w1;attribute vec3 tint;varying vec3 hue;uniform mat4 view;uniform mat4 here;uniform float skin;uniform highp sampler2D bones;uniform vec2 slide;uniform vec2 flow;attribute vec2 uv1;varying vec2 g;varying vec3 n;varying vec3 p;varying vec2 t;vec4 row(float b,float r){return texture2D(bones,vec2((r+.5)/3.,(b+.5)/skin));}vec4 mix8(float r){return w0.x*row(j0.x,r)+w0.y*row(j0.y,r)+w0.z*row(j0.z,r)+w0.w*row(j0.w,r)+w1.x*row(j1.x,r)+w1.y*row(j1.y,r)+w1.z*row(j1.z,r)+w1.w*row(j1.w,r);}void main(){vec4 w=here*vec4(place,1.);n=mat3(here)*normal;if(skin>.5){vec4 a=mix8(0.),b=mix8(1.),c=mix8(2.),v=vec4(place,1.);float k=max(dot(w0,vec4(1.))+dot(w1,vec4(1.)),.001);w=vec4(dot(a,v)/k,dot(b,v)/k,dot(c,v)/k,1.);n=vec3(dot(a.xyz,normal),dot(b.xyz,normal),dot(c.xyz,normal));}p=w.xyz;t=uv+slide;g=uv1+flow;hue=tint;gl_Position=view*w;}';
/* The side a picture may have at most, so that all of them together fit into `room` bytes of the graphics card. */
export const sideFor = (pictures: any[], most: number, room = 2 ** 31) => {
  const bytes = (side: number) =>
    pictures.reduce((sum, p) => {
      const k = Math.min(1, side / Math.max(p.w, p.h, 1));
      return sum + ((p.w * k * p.h * k * 4) / 3) * 4;
    }, 0);
  while (most > 512 && bytes(most) > room) most /= 2;
  return most;
};
/* What has a picture of how rough (green) and how metallic (blue) it is shows it by what it mirrors: a floor, a sky and two lamps.
   Hair has a colour at every point of its strands instead of a picture.
   Only `cut` above 0 says that the alpha of the picture counts: how much of the surface is there. Its colours have been multiplied by it,
   so that what is not there gives the edges no rim; that is taken back here.
   `bumps` says in red and green how far the surface leans along the picture's x and down its y, or up its y if `bumpy` is 2. Which
   way these two go on the surface is seen from how the place and the place in the picture change from one point of the screen to the
   next. At the edge of what is seen, nothing leans further away than the surface itself: it would light up there.
   `light` is what a surface shines by itself while a clip moves that, and `lit` which of it if there is a picture for that. */
export const F_SHADER = `#extension GL_OES_standard_derivatives : enable
#ifdef GL_FRAGMENT_PRECISION_HIGH
precision highp float;
#else
precision mediump float;
#endif
varying vec3 n;varying vec3 p;varying vec2 t;varying vec3 hue;
uniform sampler2D picture;uniform sampler2D shine;uniform sampler2D bumps;uniform float bumpy;uniform float has;uniform float shines;uniform vec2 matter;uniform float tinted;uniform float cut;uniform float sheer;uniform vec4 paint;uniform vec3 eye;uniform float look;
varying vec2 g;uniform sampler2D light;uniform sampler2D lit;uniform float glows;
vec3 leaning(vec3 k,vec3 e){
#ifdef GL_OES_standard_derivatives
  vec2 far=(texture2D(bumps,t).rg*2.-1.)*vec2(1.,bumpy>1.5?-1.:1.),right=dFdx(t),up=dFdy(t);
  vec3 a=cross(dFdy(p),k),b=cross(k,dFdx(p)),x=a*right.x+b*up.x,y=a*right.y+b*up.y;
  float size=max(dot(x,x),dot(y,y)),least=min(dot(k,e),.2);
  if(size>0.){
    k=normalize((x*far.x+y*far.y)*inversesqrt(size)+k*sqrt(max(1.-dot(far,far),.01)));
    float seen=dot(k,e);if(seen<least)k=normalize(k+(least-seen)*e);
  }
#endif
  return k;
}
void main(){
  vec4 c=paint;if(has>.5){vec4 q=texture2D(picture,t);c*=cut>0.?vec4(q.rgb/max(q.a,.004),q.a):vec4(q.rgb,1.);}if(c.a<cut)discard;float seen=sheer>.5?c.a:1.;
  if(tinted>.5)c.rgb=pow(max(hue,vec3(0.)),vec3(1./2.2));
  vec3 k=normalize(n),e=normalize(eye-p);
  if(bumpy>.5)k=dot(k,e)<0.?-leaning(-k,e):leaning(k,e);
  if(look>2.5){gl_FragColor=vec4(k*.5+.5,1.);return;}
  if(look>1.5){gl_FragColor=vec4(.78,.8,.86,1.);return;}
  if(look>.5){gl_FragColor=vec4(c.rgb,seen);return;}
  vec3 one=normalize(vec3(.5,.9,.6)),two=normalize(vec3(-.7,.2,-.4));if(dot(k,e)<0.)k=-k;
  float a=.34+.5*max(dot(k,one),0.)+.2*max(dot(k,two),0.)+.16*pow(max(dot(k,e),0.),3.);
  vec3 o=pow(c.rgb*a,vec3(2.07));
  if(tinted>.5)o+=(hue*.6+.02)*pow(max(dot(k,normalize(e+one)),0.),22.)*.45;
  else if(shines>.5){
    vec4 s=shines>1.5?vec4(0.,matter.y,matter.x,1.):texture2D(shine,t);float r=clamp(s.g,.06,1.),m=s.b,g=(1.-r)*(1.-r);vec3 v=reflect(-e,k),f=mix(vec3(.04),pow(c.rgb,vec3(2.2)),m);
    f+=(max(vec3(1.-r),f)-f)*pow(1.-max(dot(k,e),0.),5.);
    float light=mix(.09,.6,smoothstep(-.4-.6*r,.6+.4*r,v.y))+mix(.3,2.4,g)*pow(max(dot(v,one),0.),mix(2.,80.,g))+mix(.12,1.1,g)*pow(max(dot(v,two),0.),mix(2.,60.,g));
    o=o*(1.-m)+f*light;
  }
  if(glows>1.5)o+=2.*pow(texture2D(light,t).rgb*texture2D(lit,g).rgb,vec3(2.2));else if(glows>.5)o+=2.*pow(texture2D(light,g).rgb,vec3(2.2));
  gl_FragColor=vec4(pow(o,vec3(1./2.2)),seen);
}`;

/* How a body moves (NXA2): pieces that follow each other, one for each camera of a scene, and turns and places for each bone that moves.
   What stays the same in all pictures is there once. */
export const readMotion = (buffer?: any) => {
  const v = new DataView(buffer);
  if (buffer.byteLength < 16 || v.getUint32(0, true) !== 0x3241584e) throw new Error('This is not a movement.');
  const pieces: any[] = [],
    count = v.getUint32(8, true),
    bones = new Map();
  let at = 16,
    n = 0;
  for (let i = v.getUint32(4, true); i > 0; i -= 1) {
    const one = {
      from: v.getFloat32(at, true),
      long: v.getFloat32(at + 4, true),
      rate: v.getFloat32(at + 8, true),
      n: v.getUint32(at + 12, true),
      first: n,
    };
    pieces.push(one);
    n += one.n;
    at += 16;
  }
  for (let i = 0; i < count; i += 1) {
    const id = v.getUint32(at, true),
      has = v.getUint32(at + 4, true),
      b: any = {};
    at += 8;
    if (has & 1) {
      const all = 4 * (has & 4 ? 1 : n);
      b.r = id ? new Int16Array(buffer, at, all) : new Float32Array(buffer, at, all);
      at += b.r.byteLength;
    }
    if (has & 2) {
      b.t = new Float32Array(buffer, at, 3 * (has & 8 ? 1 : n));
      at += b.t.byteLength;
    }
    bones.set(id, b);
  }
  /* How far the pictures of a surface have gone, by the number of its shader. */
  const slides = new Map();
  for (let i = at < buffer.byteLength ? v.getUint32(at, true) : 0, o = at + 4; i > 0; i -= 1, o += 4 + 8 * n)
    slides.set(v.getUint32(o, true), new Float32Array(buffer, o + 4, 2 * n));
  const last = pieces[pieces.length - 1];
  return {
    n,
    pieces,
    bones,
    slides,
    long: last ? last.from + last.long : 0,
  };
};
/* A clip that is a single picture is shown for a moment. */
export const longOf = (m: any) => Math.max(m.long, 1 / 30);
/* Of movements that follow each other the one at a moment, the two pictures around it and how far it is between them. Both are of the same
   piece: where the camera changes, everybody is somewhere else at once. After the end it stays at the last picture. */
export const momentOf = (moves?: any, at?: any) => {
  if (!moves || !moves.length) return null;
  let m = moves[0],
    left = at;
  for (let c = 1; c < moves.length && left >= longOf(m); c += 1) {
    left -= longOf(m);
    m = moves[c];
  }
  let p = m.pieces[0];
  for (const one of m.pieces) {
    if (left < one.from - 1e-4) break;
    p = one;
  }
  const f = Math.min(Math.max(0, left - p.from), p.long) * p.rate,
    i = Math.min(Math.floor(f + 1e-4), p.n - 1),
    j = Math.min(i + 1, p.n - 1),
    wide = Math.min(1, p.long * p.rate - i); // the last picture may come sooner than the others
  return {
    m,
    i: p.first + i,
    j: p.first + j,
    k: j > i && wide > 1e-4 ? Math.min(1, Math.max(0, f - i) / wide) : 0,
  };
};
export const turnAt = (x: any, { i, j, k }: any) => {
  const one = x.length === 4,
    p = one ? 0 : i * 4,
    q = one ? 0 : j * 4,
    s = x[p] * x[q] + x[p + 1] * x[q + 1] + x[p + 2] * x[q + 2] + x[p + 3] * x[q + 3] < 0 ? -k : k,
    r = [0, 1, 2, 3].map((c) => x[p + c] * (1 - k) + x[q + c] * s),
    l = Math.hypot(r[0], r[1], r[2], r[3]) || 1;
  return r.map((c) => c / l);
};
export const spotAt = (x: any, { i, j, k }: any) =>
  x.length === 3 ? [x[0], x[1], x[2]] : [0, 1, 2].map((c) => x[i * 3 + c] * (1 - k) + x[j * 3 + c] * k);
/* Some movements do not say how a body stands but what comes on top of that, such as an effort. All their turns are next to none, also those of
   bones that are turned far when the body is at rest. */
export const isAdded = (m: any, bones: any[]) => {
  const far = bones.map((b) => [b, m.bones.get(b.id)]).filter(([b, a]) => a?.r && Math.abs(b.r[3]) < 0.97);
  return far.length > 4 && far.filter(([, a]) => Math.abs(a.r[3]) > 0.99 * 32767).length > 0.85 * far.length;
};
/* One turn after another. */
export const turnOn = ([a, b, c, d]: any, [x, y, z, w]: any) => [
  d * x + a * w + b * z - c * y,
  d * y - a * z + b * w + c * x,
  d * z + a * y - b * x + c * w,
  d * w - a * x - b * y - c * z,
];
/* Bone 0 of a movement is where the whole body, thing or camera is. Who is taller than the usual size also goes farther. */
export const placeOf = (now?: any, size = 1) => {
  const b = now && now.m.bones.get(0);
  return b
    ? M4.node({
        rotation: b.r && turnAt(b.r, now),
        translation: b.t && spotAt(b.t, now).map((v) => v * size),
        scale: size !== 1 && [size, size, size],
      })
    : null;
};
/* How tall somebody in a scene is. People's movements are made for the usual size, and the game makes everybody as tall as they are. The scene says
   where they are at one second of their movement: that place is as many times as far from the middle as they are taller. */
export const sizeOf = (m?: any, stand?: any) => {
  const b = stand && m.bones.get(0);
  if (!b || !b.t) return 1;
  const at = spotAt(b.t, momentOf([m], stand[0])),
    is = [stand[1], stand[3], -stand[2]],
    far = Math.hypot(...at),
    size = at.reduce((sum, v, c) => sum + v * is[c], 0) / (far * far || 1),
    off = Math.hypot(...at.map((v, c) => v * size - is[c]));
  return far > 0.05 && off < 0.05 && size > 0.5 && size < 1.5 ? Math.round(size * 1000) / 1000 : 1;
};
/* Hair is grown from strands and has no picture; the game chooses its colour while it draws. */
export const HAIR = /(^|_)(hair(?!accs)|beard|brows|lashes|mustache|stubble|bodyhair|chesthair)/;
export const SKIN = /^(hand|feet)_|head_(?!.*(eyes|eyecap|lash|base_000))/;
/* The usual colour of skin in a picture: of a face, the forehead, where no hair is painted. */
export const toneOf = (c?: any, face?: any) => {
  const [x, y, w, k] = face ? [0.42, 0.18, 0.16, 0.05] : [0.35, 0.4, 0.3, 0.3],
    m = document.createElement('canvas');
  m.width = m.height = 16;
  const n = m.getContext('2d', {
    willReadFrequently: true,
  });
  n.drawImage(c, x * c.width, y * c.height, w * c.width, k * c.height, 0, 0, 16, 16);
  const d = n.getImageData(0, 0, 16, 16).data,
    t = [0, 0, 0];
  for (let i = 0; i < d.length; i += 4) for (let a = 0; a < 3; a += 1) t[a] += d[i + a];
  return t.map((v) => Math.max(0.02, v / 256 / 255));
};
export const PLAY = 'M7 4.5v15l12-7.5z',
  PAUSE = 'M6 5h4v14H6zM14 5h4v14h-4z';

/* A weapon may be shown used or worn: the address of its model, and the choice between them. */
export const WORN = [
    [0, 'As new'],
    [50, 'Used'],
    [100, 'Worn'],
  ],
  isWeapon = (name?: any) => /^w_/i.test(name);
export const wornAt = (src?: any, how?: any) => (src && how ? src.replace(/^live\/model\//, 'live/worn/' + how + '/') : src);
export const wornPick = (how?: any, go?: any) => (
  <select key="worn" aria-label="How worn it is" title="How worn it is" value={how} onChange={(e) => go(+e.target.value)}>
    {WORN.map(([v, t]) => (
      <option key={v} value={v}>
        {t}
      </option>
    ))}
  </select>
);
export class Model3D extends Component<any, any> {
  [key: string]: any;
  state: any = {
    note: 'Building the model',
    on: true,
    at: 0,
    move: '',
    cam: true,
  };
  ref = (el?: any) => {
    this.el = el;
  };
  componentDidMount() {
    if (this.props.own) this.props.own(this);
    this.ro = new ResizeObserver(() => this.draw());
    this.ro.observe(this.el.parentNode);
    this.el.addEventListener('wheel', this.wheel, {
      passive: false,
    });
    if (this.props.cast) this.gather();
    else {
      this.load();
      this.motion();
    }
  }
  componentDidUpdate(was?: any) {
    const A = shell.current;
    if (A.tongue) A.tongue(this.el.parentNode);
    if (this.props.cast) {
      if (was.cast !== this.props.cast) this.gather();
      else if (was.look !== this.props.look || was.quality !== this.props.quality) this.draw();
      return;
    }
    if (was.motion !== this.props.motion) this.motion();
    if (was.src !== this.props.src) this.load();
    else if (was.off !== this.props.off || was.look !== this.props.look || was.quality !== this.props.quality) this.draw();
  }
  componentWillUnmount() {
    this.over = true;
    cancelAnimationFrame(this.beat);
    if (this.film) this.film.stop('', false).catch(() => {});
    if (this.props.own) this.props.own(null);
    this.ro.disconnect();
    if (this.gl) {
      const x = this.gl.getExtension('WEBGL_lose_context');
      if (x) x.loseContext();
    }
  }
  /* One movement, or several that follow each other. */
  motion = async () => {
    const list = this.props.motion || null;
    this.moves = null;
    this.at = 0;
    cancelAnimationFrame(this.beat);
    this.beat = 0;
    if (!list || !list.length) {
      if (this.state.move)
        this.setState({
          move: '',
        });
      return this.draw();
    }
    this.setState({
      move: 'Reading the movement',
      at: 0,
      on: true,
    });
    try {
      const all = [];
      for (const url of list) {
        const r = await fetch(at(url));
        if (!r.ok) throw new Error('This movement could not be read.');
        const m = readMotion(await r.arrayBuffer());
        if (this.over || list !== this.props.motion) return;
        if (m.bones.size || m.slides.size) all.push(m);
      }
      if (!all.length) throw new Error('This clip only holds values for the game. Nothing in it can be seen.');
      this.moves = all;
      this.long = all.reduce((a, m) => a + longOf(m), 0);
      this.setState({
        move: '',
      });
      this.run();
    } catch (e) {
      if (!this.over && list === this.props.motion)
        this.setState({
          move: e.message,
        });
    }
  };
  run = () => {
    cancelAnimationFrame(this.beat);
    let last = performance.now(),
      told = 0;
    const step = (now?: any) => {
      if (this.over || !(this.moves || this.scene)) return;
      if (this.state.on) {
        let at = this.at + Math.min(0.2, (now - last) / 1000);
        if (at >= this.long) {
          if (this.props.end && this.props.end()) {
            this.at = this.long - 1e-3;
            return this.draw();
          }
          at %= this.long;
        }
        this.at = at;
        this.draw();
        if (now - told > 120) {
          told = now;
          this.setState({
            at: this.at,
          });
        }
      }
      last = now;
      this.beat = requestAnimationFrame(step);
    };
    this.beat = requestAnimationFrame(step);
  };
  seek = (e?: any) => {
    this.at = Math.min(+e.target.value, this.long - 1e-3);
    this.setState({
      at: this.at,
    });
    this.draw();
  };
  /* Every bone where the movement has it now, as matrices from the model's own pose. A matrix has its columns one after the other. */
  pose(skin?: any) {
    const now = momentOf(skin.moves || this.moves, this.at),
      n = skin.bones.length,
      out = skin.out || (skin.out = new Float32Array(12 * n)),
      W = skin.world || (skin.world = new Float32Array(16 * n)),
      root = placeOf(now, skin.who?.size),
      mul = (o?: any, oi?: any, a?: any, ai?: any, b?: any) => {
        for (let c = 0; c < 4; c += 1)
          for (let r = 0; r < 3; r += 1)
            o[oi + c * 4 + r] =
              a[ai + r] * b[c * 4] + a[ai + 4 + r] * b[c * 4 + 1] + a[ai + 8 + r] * b[c * 4 + 2] + (c === 3 ? a[ai + 12 + r] : 0);
      },
      J = new Float32Array(16);
    if (now && skin.asked !== now.m) {
      skin.asked = now.m;
      skin.added = isAdded(now.m, skin.bones);
    }
    for (const i of skin.order) {
      const b = skin.bones[i],
        a = now && now.m.bones.get(b.id);
      let here =
        b.still ||
        (b.still = M4.node({
          rotation: b.r,
          translation: b.t,
          scale: b.s,
        }));
      if (a) {
        const r = a.r && turnAt(a.r, now),
          t = a.t && spotAt(a.t, now);
        here = M4.node({
          rotation: !r ? b.r : skin.added ? turnOn(b.r, r) : r,
          translation: !t ? b.t : skin.added ? t.map((v, c) => v + b.t[c]) : t,
          scale: b.s,
        });
      }
      if (b.up >= 0) mul(W, i * 16, W, b.up * 16, here);
      else if (root) mul(W, i * 16, root, 0, here);
      else W.set(here, i * 16);
      mul(J, 0, W, i * 16, b.back);
      for (let y = 0; y < 3; y += 1) for (let x = 0; x < 4; x += 1) out[i * 12 + y * 4 + x] = J[x * 4 + y];
    }
    return out;
  }
  /* Whether the scene does not show somebody or something now: a phone comes out of a pocket. */
  hides(who?: any) {
    return !!who && who.hidden.some(([from, to]) => this.at >= from - 1e-4 && this.at < to - 1e-4);
  }
  /* How far a body that moves alone has gone from where it stands without a movement: one looks at it, not at where it was. */
  gone() {
    if (!this.moves) return [0, 0, 0];
    const now = momentOf(this.moves, this.at),
      first = momentOf(this.moves, 0),
      is = placeOf(now),
      was = placeOf(first),
      skin = this.skins && this.skins[0],
      go = is && was ? [0, 1, 2].map((c) => is[12 + c] - was[12 + c]) : [0, 0, 0];
    if (!skin) return was ? go.map((v, c) => v + was[12 + c]) : go;
    const b = skin.bones[skin.order[0]],
      a = first.m.bones.get(b.id),
      from = a && a.t ? spotAt(a.t, first) : b.t,
      at = was ? M4.at(was, from) : from;
    return go.map((v, c) => v + at[c] - b.t[c]);
  }
  dress(skin?: any) {
    const gl = this.gl;
    if (!skin.tex) {
      skin.tex = gl.createTexture();
      gl.bindTexture(gl.TEXTURE_2D, skin.tex);
      [
        [gl.TEXTURE_MIN_FILTER, gl.NEAREST],
        [gl.TEXTURE_MAG_FILTER, gl.NEAREST],
        [gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE],
        [gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE],
      ].forEach(([a, b]) => gl.texParameteri(gl.TEXTURE_2D, a, b));
    } else gl.bindTexture(gl.TEXTURE_2D, skin.tex);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, 3, skin.bones.length, 0, gl.RGBA, gl.FLOAT, this.pose(skin));
  }
  /* What the last model took of the graphics card, but for the pictures in `stay`. */
  free(stay?: any) {
    const gl = this.gl;
    (this.parts || []).forEach((p) => {
      ['place', 'normal', 'uv', 'uv1', 'index', 'hue', 'j0', 'w0', 'j1', 'w1'].forEach((k) => p[k] && gl.deleteBuffer(p[k]));
    });
    ['pictures', 'clears'].forEach((kind) => {
      const all = this[kind] || new Map();
      this[kind] = new Map();
      all.forEach((one, p) => {
        if (one.tex && stay?.has(p)) this[kind].set(p, one);
        else if (one.tex) gl.deleteTexture(one.tex);
      });
    });
    this.due = new Set();
    (this.parts ? this.skins : []).forEach((k) => {
      if (k.tex) gl.deleteTexture(k.tex);
      k.tex = null;
    });
    this.parts = null;
  }
  /* A file of a scene, asked for once and kept while this scene or the next needs it. Four are on their way at the same time. */
  want(url?: any, how?: any) {
    const files = (this.files ||= new Map());
    if (!files.has(url)) {
      const one = new Promise((ok, no) => {
        (this.queue ||= []).push({
          url,
          go: async () => {
            try {
              const r = await fetch(at(url));
              if (!r.ok) throw new Error('This part of the scene could not be read.');
              ok(how(await r.arrayBuffer()));
            } catch (e) {
              files.delete(url);
              no(e);
            }
          },
        });
      });
      one.catch(() => 0);
      files.set(url, one);
      this.fetchMore();
    }
    return files.get(url);
  }
  fetchMore() {
    this.busy ||= 0;
    while (this.busy < 4 && this.queue.length && !this.over) {
      this.busy += 1;
      this.queue
        .shift()
        .go()
        .then(() => {
          this.busy -= 1;
          this.fetchMore();
        });
    }
  }
  /* The files of a scene: the cameras and movements, which are small, then the models. */
  ask(cast?: any) {
    cast.shots.forEach((s) => this.want(s[2], readMotion));
    cast.actors.forEach((a) => this.want(a.motion, readMotion));
    cast.actors.forEach((a) => this.want(a.src, readGlb));
  }
  /* Files that neither of these scenes needs are given up. Those of the first one come first. */
  keepFor(...casts: any[]) {
    const all = casts.filter(Boolean).flatMap((c) => [...c.shots.map((s) => s[2]), ...c.actors.map((a) => a.motion), ...c.actors.map((a) => a.src)]),
      place = new Map(all.reverse().map((url, i) => [url, all.length - i]));
    this.queue = (this.queue || []).filter((one) => place.has(one.url)).sort((x, y) => place.get(x.url) - place.get(y.url));
    (this.files || new Map()).forEach((_, url) => place.has(url) || this.files.delete(url));
  }
  /* A scene: everybody and everything in it with their own movement, all by one clock, and the cameras that film it. */
  gather = async () => {
    const cast = this.props.cast,
      mark = (this.mark = (this.mark || 0) + 1),
      late = () => this.over || mark !== this.mark,
      // the scene goes on with its next section: what one sees stays until all that comes is there
      on = !!this.scene && !this.still && this.scene.of === cast.of,
      lost = [];
    cancelAnimationFrame(this.beat);
    this.still = false;
    this.keepFor(cast, this.props.after);
    if (!on) {
      this.free();
      this.scene = null;
      this.moves = null;
      this.at = 0;
      this.touched = false;
    }
    this.setState({
      note: on ? '' : 'Building the scene',
      move: '',
      on: true,
      come: 0,
      ...(on ? {} : { at: 0, cam: true }),
    });
    if (!cast.actors.length) {
      if (on) {
        this.free();
        this.scene = null;
      }
      return this.setState({
        note: 'No model of this scene is in your game files.',
      });
    }
    try {
      this.ask(cast);
      const all = cast.actors.map((a) => Promise.all([this.want(a.motion, readMotion), this.want(a.src, readGlb)]).catch(() => null)),
        shots = [];
      for (const [from, to, url, start] of cast.shots) {
        const m = await this.want(url, readMotion).catch(() => null);
        if (late()) return;
        if (m && m.bones.get(0) && m.bones.get(1))
          shots.push({
            from,
            to,
            start: start || 0,
            m,
          });
      }
      if (on) {
        let come = 0;
        await Promise.all(
          all.map((one) =>
            one.then(() => {
              come += 1;
              if (!late()) this.setState({ come });
            }),
          ),
        );
        if (late()) return;
        const stay = new Set();
        for (const one of all) (await one)?.[1].forEach((p) => [p.img, p.shine, p.bump].forEach((x) => x && stay.add(x)));
        this.still = true;
        this.free(stay);
      }
      this.open();
      this.parts = [];
      this.skins = [];
      this.at = 0;
      this.long = cast.long;
      this.scene = {
        of: cast.of,
        shots,
        actors: [],
      };
      if (!on) this.around();
      for (let n = 0; n < all.length; n += 1) {
        const a = cast.actors[n],
          got = await all[n];
        if (late()) return;
        if (got) {
          const [m, parts] = got,
            skins = new Map(),
            who = {
              key: a.key,
              moves: [m],
              hidden: a.hidden || [],
              size: sizeOf(m, a.stand),
            },
            own = (s?: any) => {
              if (!s) return null;
              if (!skins.has(s))
                skins.set(s, {
                  bones: s.bones,
                  order: s.order,
                  moves: who.moves,
                  who,
                });
              return skins.get(s);
            };
          this.scene.actors.push(who);
          this.add(
            parts.map((p) => ({
              ...p,
              skin: own(p.skin),
              who,
            })),
          );
        } else lost.push(a.key);
        if (on) continue;
        if (!this.touched) this.around();
        this.setState({
          note: '',
          come: n + 1,
        });
        this.draw();
      }
      if (this.props.lost) this.props.lost(lost);
      if (!this.scene.actors.length) throw new Error('No model of this scene could be read.');
      // it starts when its pictures are there, so that nobody comes in grey
      for (let i = 0; i < 100 && this.due.size && !late(); i += 1) await new Promise((r) => setTimeout(r, 30));
      if (late()) return;
      if (on) {
        this.still = false;
        if (!this.state.cam) this.around();
        this.setState({
          at: 0,
          come: all.length,
        });
      }
      this.run();
      // while this one plays, the next one is fetched
      if (this.props.after) this.ask(this.props.after);
    } catch (e) {
      if (!late()) {
        this.still = false;
        this.setState({
          note: e.message,
        });
      }
    }
  };
  /* The middle of the scene: where everybody is when it starts. */
  around() {
    const seen = this.scene.actors.filter((a) => !a.hidden.length),
      at = (seen.length ? seen : this.scene.actors)
        .map((a) => placeOf(momentOf(a.moves, 0), a.size))
        .filter(Boolean)
        .map((m) => [m[12], m[13], m[14]]),
      near = at.length
        ? [0, 1, 2].map((c) => {
            const l = at.map((p) => p[c]).sort((a, b) => a - b);
            return l[l.length >> 1];
          })
        : [0, 0, 0];
    const off = at.map((p) => Math.hypot(p[0] - near[0], p[1] - near[1], p[2] - near[2])).sort((a, b) => a - b);
    this.home = near;
    this.size = Math.max(1.2, Math.min(5, (off[Math.floor(off.length * 0.6)] || 0) + 0.8));
    this.mid = [...near];
    this.turn = 0.7;
    this.tilt = 0.25;
    this.far = 2.7;
  }
  /* The camera that films now: its place, and how it sees on a screen of this shape. The game's pictures are 16 by 9; a narrower window shows as much from side to side.
     A camera films until the next one does. */
  film1(shape?: any) {
    if (!this.scene || !this.state.cam) return null;
    let s = this.scene.shots[0];
    for (const one of this.scene.shots) {
      if (this.at < one.from - 1e-4) break;
      s = one;
    }
    if (!s) return null;
    const now = momentOf([s.m], this.at - s.from + s.start),
      m = placeOf(now),
      high = (spotAt(s.m.bones.get(1).t, now)[0] * Math.PI) / 180,
      f = 2 * Math.atan(Math.tan(Math.max(0.02, Math.min(2.6, high)) / 2) * Math.max(1, 16 / 9 / shape));
    return {
      m,
      view: M4.mul(M4.lens(f, shape, 0.05, 600), M4.back(m)),
    };
  }
  /* Whoever takes hold of the picture looks on from where the camera was. */
  leave() {
    this.touched = true;
    const s = this.film1(16 / 9);
    if (!s) return;
    const eye = [s.m[12], s.m[13], s.m[14]],
      f = [-s.m[8], -s.m[9], -s.m[10]],
      l = Math.max(
        0.6,
        Math.min(
          12,
          ...this.scene.actors
            .filter((a) => !this.hides(a))
            .map((a) => placeOf(momentOf(a.moves, this.at), a.size))
            .filter(Boolean)
            .map((m) => (m[12] - eye[0]) * f[0] + (m[13] - eye[1]) * f[1] + (m[14] - eye[2]) * f[2])
            .filter((d) => d > 0.3),
        ),
      );
    this.mid = eye.map((v, c) => v + f[c] * l);
    this.turn = Math.atan2(-f[0], -f[2]);
    this.tilt = Math.asin(Math.max(-1, Math.min(1, -f[1])));
    this.far = l / (this.size * Math.max(1, this.el.height / this.el.width));
    this.setState({
      cam: false,
    });
  }
  load = async () => {
    const src = this.props.src,
      bare = (s?: any) => (s || '').replace(/^live\/(model|worn\/\d+)\//, '');
    this.free();
    if (!src) return;
    this.setState({
      note: 'Building the model',
    });
    try {
      const r = await fetch(at(src));
      if (!r.ok) throw new Error('The model could not be read.');
      const parts = readGlb(await r.arrayBuffer());
      if (this.over || src !== this.props.src) return;
      if (!parts.length) throw new Error('This file has no shape to show.');
      this.start(parts, bare(this.shown) === bare(src));
      this.shown = src;
      this.setState({
        note: '',
      });
      if (this.props.parts) this.props.parts([...new Set(parts.map((p) => p.name))]);
    } catch (e) {
      if (!this.over)
        this.setState({
          note: e.message,
        });
    }
  };
  open() {
    if (this.gl) return;
    const gl = (this.gl = this.el.getContext('webgl', {
      antialias: true,
      alpha: true,
    }));
    if (!gl) throw new Error('This computer can’t show models. Turn on hardware acceleration in Settings.');
    this.big = gl.getExtension('OES_element_index_uint');
    gl.getExtension('OES_standard_derivatives');
    this.fine = gl.getExtension('EXT_texture_filter_anisotropic');
    this.finest = this.fine ? Math.min(16, gl.getParameter(this.fine.MAX_TEXTURE_MAX_ANISOTROPY_EXT)) : 1;
    this.deep = gl.getExtension('OES_texture_float') && gl.getParameter(gl.MAX_VERTEX_TEXTURE_IMAGE_UNITS) > 0;
    const sh = (k?: any, s?: any) => {
        const x = gl.createShader(k);
        gl.shaderSource(x, s);
        gl.compileShader(x);
        if (!gl.getShaderParameter(x, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(x));
        return x;
      },
      p = gl.createProgram();
    gl.attachShader(p, sh(gl.VERTEX_SHADER, V_SHADER));
    gl.attachShader(p, sh(gl.FRAGMENT_SHADER, F_SHADER));
    gl.bindAttribLocation(p, 0, 'place');
    gl.linkProgram(p);
    gl.useProgram(p);
    this.loc = {};
    ['place', 'normal', 'uv', 'uv1', 'j0', 'w0', 'j1', 'w1', 'tint'].forEach((n) => {
      this.loc[n] = gl.getAttribLocation(p, n);
    });
    [
      'view',
      'here',
      'picture',
      'has',
      'paint',
      'eye',
      'look',
      'skin',
      'bones',
      'shine',
      'shines',
      'bumps',
      'bumpy',
      'matter',
      'tinted',
      'cut',
      'sheer',
      'slide',
      'flow',
      'light',
      'lit',
      'glows',
    ].forEach((n) => {
      this.loc['u_' + n] = gl.getUniformLocation(p, n);
    });
    gl.enable(gl.DEPTH_TEST);
    gl.polygonOffset(-1, -4);
  }
  start(parts?: any, same?: any) {
    this.open();
    this.parts = [];
    this.skins = [];
    const [lo, hi] = this.add(parts);
    this.home = lo.map((v, i) => (v + hi[i]) / 2);
    this.size = Math.max(1e-4, Math.hypot(...lo.map((v, i) => hi[i] - v)) / 2);
    // the same model in another state is looked at from where one was
    if (!same) {
      this.mid = [...this.home];
      this.turn = 0.7;
      this.tilt = 0.35;
      this.far = 2.7;
    }
    this.draw();
  }
  /* A picture on the graphics card, there once for all parts that show it alike. `use` gets it when it is there.
     `kind` says what it holds: 'skin', or 'clear' if its alpha says how much of the surface is there. All others are taken exactly
     as they are: on a solid surface, the game keeps something else in the alpha. */
  picture(p?: any, most?: any, kind?: any, use?: any) {
    const clear = kind === 'clear',
      all = clear ? this.clears : this.pictures,
      known = all.get(p);
    if (known) {
      // the part that asks is in the list of parts only after this
      if (known.tex) Promise.resolve().then(() => !this.over && all.get(p) === known && (use(known), this.draw()));
      else {
        known.uses.push(use);
        known.skin ||= kind === 'skin';
      }
      return;
    }
    const one: any = {
        uses: [use],
        skin: kind === 'skin',
      },
      gl = this.gl,
      due = this.due,
      side = (v?: any) => Math.min(most, 2 ** Math.round(Math.log2(Math.max(1, v)))),
      [w, h] = [side(p.w), side(p.h)],
      wanted = () => !this.over && (clear ? this.clears : this.pictures).get(p) === one;
    all.set(p, one);
    due.add(one);
    createImageBitmap(p.file, {
      colorSpaceConversion: 'none',
      premultiplyAlpha: clear ? 'premultiply' : 'none',
      ...(w === p.w && h === p.h
        ? {}
        : {
            resizeWidth: w,
            resizeHeight: h,
            resizeQuality: 'high',
          }),
    })
      .then((im) => {
        if (wanted()) {
          one.tex = gl.createTexture();
          gl.activeTexture(gl.TEXTURE0);
          gl.bindTexture(gl.TEXTURE_2D, one.tex);
          gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, im);
          gl.generateMipmap(gl.TEXTURE_2D);
          gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
          // a surface that is seen from the side stays sharp
          if (this.fine) gl.texParameterf(gl.TEXTURE_2D, this.fine.TEXTURE_MAX_ANISOTROPY_EXT, this.finest);
          if (one.skin) one.tones = [toneOf(im, false), toneOf(im, true)];
          one.uses.forEach((f) => f(one));
          this.draw();
        }
        im.close();
      })
      .catch(() => {})
      .finally(() => due.delete(one));
  }
  /* The pictures of a part's own light, asked for when a clip first moves them. None until they are all there. */
  lamps(p?: any) {
    if (!p.lamps) {
      const names = [p.glow.light, p.glow.lit].filter(Boolean);
      p.lamps = names.map(() => null);
      names.forEach((name, k) =>
        this.lamp(name)
          .then((file) => {
            if (!this.over && this.parts?.includes(p)) this.picture(file, 1024, 'values', (one) => (p.lamps[k] = one.tex));
          })
          .catch(() => {}),
      );
    }
    return p.lamps.every(Boolean) ? p.lamps : null;
  }
  /* A texture of the game with its size, asked for once. */
  lamp(name?: any) {
    const files = (this.lampFiles ||= new Map());
    if (!files.has(name))
      files.set(
        name,
        fetch(at('live/png/' + name)).then(async (r) => {
          if (!r.ok) throw new Error(r.statusText);
          const file = await r.blob(),
            size = new DataView(await file.slice(16, 24).arrayBuffer());
          return { file, w: size.getUint32(0), h: size.getUint32(4) };
        }),
      );
    return files.get(name);
  }
  /* Whether the clip only moves pictures on a surface that no shape of the model has. */
  empty() {
    const all = !this.scene && this.moves;
    return !!all && !!this.parts && !all.some((m) => m.bones.size || this.parts.some((p) => m.slides.has(p.shader)));
  }
  /* Parts of a model on the graphics card. Returns the ends of the box they are in. */
  add(parts?: any) {
    const gl = this.gl,
      lo = [Infinity, Infinity, Infinity],
      hi = [-Infinity, -Infinity, -Infinity],
      buf = (d?: any, k?: any) => {
        const b = gl.createBuffer();
        gl.bindBuffer(k, b);
        gl.bufferData(k, d, gl.STATIC_DRAW);
        return b;
      },
      more = (d?: any) => (d ? buf(d, gl.ARRAY_BUFFER) : null),
      most = sideFor(
        [...new Set([...this.pictures.keys(), ...this.clears.keys(), ...parts.flatMap((p) => [p.img, p.shine, p.bump])])].filter(Boolean),
        {
          Low: 512,
          Medium: 1024,
          High: Math.min(8192, gl.getParameter(gl.MAX_TEXTURE_SIZE)),
        }[this.props.quality] || 1024,
      );
    if (this.deep) this.skins.push(...new Set(parts.map((p) => p.skin).filter(Boolean)));
    this.parts.push(
      ...parts.map((p) => {
        for (let i = 0; i < p.place.length; i += 3 * Math.max(1, Math.floor(p.place.length / 60000))) {
          const q = M4.at(p.m, [p.place[i], p.place[i + 1], p.place[i + 2]]);
          for (let a = 0; a < 3; a += 1) {
            lo[a] = Math.min(lo[a], q[a]);
            hi[a] = Math.max(hi[a], q[a]);
          }
        }
        let n = p.normal;
        if (!n) {
          n = new Float32Array(p.place.length);
          const ix = p.index,
            c = ix ? ix.length : p.place.length / 3;
          for (let i = 0; i + 2 < c; i += 3) {
            const [a, b, d] = [0, 1, 2].map((k) => (ix ? ix[i + k] : i + k) * 3),
              P = p.place,
              u = [P[b] - P[a], P[b + 1] - P[a + 1], P[b + 2] - P[a + 2]],
              w = [P[d] - P[a], P[d + 1] - P[a + 1], P[d + 2] - P[a + 2]],
              q = [u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]];
            [a, b, d].forEach((o) => {
              n[o] += q[0];
              n[o + 1] += q[1];
              n[o + 2] += q[2];
            });
          }
        }
        const small = p.index && !this.big ? new Uint16Array(p.index) : p.index,
          o: any = {
            who: p.who,
            points: p.place.length / 3,
            skin: this.deep && p.skin,
            j0: more(p.j0),
            w0: more(p.w0),
            j1: more(p.j1),
            w1: more(p.w1),
            name: p.name,
            ix: small,
            m: p.m,
            hue: more(p.hue),
            cut: p.cut,
            sheer: p.sheer,
            laid: p.laid,
            matter: p.matter,
            shine: null,
            bump: null,
            upright: p.upright,
            paint: !p.img && !p.hue && HAIR.test(p.name) ? [0.17, 0.115, 0.08, 1] : p.paint,
            place: buf(p.place, gl.ARRAY_BUFFER),
            normal: buf(n, gl.ARRAY_BUFFER),
            uv: p.uv && buf(p.uv, gl.ARRAY_BUFFER),
            uv1: more(p.uv1),
            glow: p.glow,
            shader: p.shader,
            index: small && buf(small, gl.ELEMENT_ARRAY_BUFFER),
            count: p.index ? p.index.length : p.place.length / 3,
            tex: null,
          };
        if (p.img)
          this.picture(p.img, most, p.cut > 0 ? 'clear' : SKIN.test(o.name) ? 'skin' : 'colour', (one) => {
            if (one.tones && SKIN.test(o.name)) o.tone = one.tones[/head_/.test(o.name) ? 1 : 0];
            o.tex = one.tex;
            this.skin(o.who);
          });
        ['shine', 'bump'].forEach(
          (k) =>
            p[k] &&
            this.picture(p[k], most, 'values', (one) => {
              o[k] = one.tex;
            }),
        );
        return o;
      }),
    );
    const long = 4 * this.parts.reduce((a, p) => Math.max(a, p.points), 1);
    if (!this.none || this.noneOf < long) {
      gl.deleteBuffer(this.none || null);
      this.none = buf(new Float32Array(long), gl.ARRAY_BUFFER);
      this.noneOf = long;
    }
    return [lo, hi];
  }
  /* One tone for the whole body. The game mixes the skin of hands and legs to match the face; a face without a picture of its own takes theirs. */
  skin(who?: any) {
    const l = (this.parts || []).filter((p) => p.who === who),
      face = l.find((p) => /head_/.test(p.name) && !/_eyes/.test(p.name) && SKIN.test(p.name)),
      body = l.filter((p) => /^(hand|feet)_/.test(p.name) && p.tone);
    if (!face || !body.length) return;
    // a face in shades of grey is a map that the game colours, not a picture of skin
    const grey = face.tone && Math.max(...face.tone) - Math.min(...face.tone) < 0.1 * Math.max(...face.tone);
    if (!face.tone || grey) {
      const t = (body.find((p) => /^hand_/.test(p.name)) || body[0]).tone;
      if (grey) face.paint = [0, 1, 2].map((k) => t[k] / face.tone[k]).concat(1);
      else if (!face.tex) face.paint = [t[0], t[1], t[2], 1];
      body.forEach((p) => {
        p.paint = [0, 1, 2].map((k) => t[k] / p.tone[k]).concat(1);
      });
      return;
    }
    face.paint = [1, 1, 1, 1]; // it had the hands' tone until its own picture was there
    body.forEach((p) => {
      p.paint = [0, 1, 2].map((k) => Math.min(2.5, face.tone[k] / p.tone[k])).concat(1);
    });
  }
  draw = () => {
    if (this.wait || this.still || !this.parts) return;
    this.wait = true;
    requestAnimationFrame(() => {
      this.wait = false;
      if (!this.over && !this.still && this.parts) this.paint();
    });
  };
  paint() {
    const gl = this.gl,
      el = this.el,
      d = Math.min(
        devicePixelRatio,
        {
          Low: 1,
          Medium: 1.5,
          High: 2,
        }[this.props.quality] || 1.5,
      ),
      w = Math.max(2, Math.round(el.clientWidth * d)),
      hh = Math.max(2, Math.round(el.clientHeight * d));
    if (el.width !== w || el.height !== hh) {
      el.width = w;
      el.height = hh;
    }
    gl.viewport(0, 0, w, hh);
    if (this.solid) {
      const c = (
        getComputedStyle(this.el)
          .getPropertyValue('--bg')
          .match(/[0-9a-f]{2}/gi) || ['0c', '0c', '0c']
      )
        .slice(0, 3)
        .map((x) => parseInt(x, 16) / 255);
      gl.clearColor(c[0], c[1], c[2], 1);
    } else gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    const shot = this.film1(w / hh),
      go = this.scene ? [0, 0, 0] : this.gone(),
      mid = this.mid.map((v, c) => v + go[c]),
      r = this.size * this.far * Math.max(1, hh / w),
      eye = shot
        ? [shot.m[12], shot.m[13], shot.m[14]]
        : [
            mid[0] + r * Math.cos(this.tilt) * Math.sin(this.turn),
            mid[1] + r * Math.sin(this.tilt),
            mid[2] + r * Math.cos(this.tilt) * Math.cos(this.turn),
          ],
      view = shot ? shot.view : M4.mul(M4.lens(0.75, w / hh, this.size * 0.02, this.size * 40), M4.look(eye, mid)),
      at = this.loc,
      off = this.props.off || [];
    gl.uniformMatrix4fv(at.u_view, false, view);
    gl.uniform3fv(at.u_eye, eye);
    gl.uniform1i(at.u_picture, 0);
    const look = this.props.look || 0;
    gl.uniform1f(at.u_look, look);
    /* What a part lacks comes from a buffer of zeros: an attribute that is switched off brings the graphics layer down. */
    const feed = (b?: any, a?: any, n?: any) => {
      if (a < 0) return;
      gl.bindBuffer(gl.ARRAY_BUFFER, b || this.none);
      gl.enableVertexAttribArray(a);
      gl.vertexAttribPointer(a, n, gl.FLOAT, false, 0, 0);
    };
    gl.activeTexture(gl.TEXTURE1);
    this.skins.forEach((k) => this.hides(k.who) || this.dress(k));
    gl.uniform1i(at.u_bones, 1);
    gl.uniform1i(at.u_shine, 2);
    gl.uniform1i(at.u_bumps, 3);
    gl.uniform1i(at.u_light, 4);
    gl.uniform1i(at.u_lit, 5);
    gl.activeTexture(gl.TEXTURE0);
    const spots = new Map(),
      placed = (p?: any) => {
        const moves = p.who ? p.who.moves : this.moves;
        if (!moves) return p.m;
        if (!spots.has(moves)) spots.set(moves, placeOf(momentOf(moves, this.at), p.who?.size));
        const m = spots.get(moves);
        return m ? M4.mul(m, p.m) : p.m;
      };
    /* The pictures of neon signs and running water move over their surface. Whole pictures are left out: far numbers are not exact. */
    const slid = (p?: any) => {
      const now = momentOf(p.who ? p.who.moves : this.moves, this.at),
        all = now && now.m.slides.get(p.shader);
      if (all) return [all[2 * now.i] % 1, all[2 * now.i + 1] % 1];
      // all lights of the model are on then, also those that stand still
      return now && now.m.slides.size && p.glow ? [0, 0] : null;
    };
    /* What lies on a surface comes after all solid ones, and what one sees through last, over what is behind it. */
    const turn = (p?: any) => (p.laid ? 1 : p.sheer ? 2 : 0);
    [0, 1, 2]
      .flatMap((k) => this.parts.filter((p) => turn(p) === k))
      .forEach((p) => {
        if (off.includes(p.name) || this.hides(p.who)) return;
        if (p.sheer) {
          gl.enable(gl.BLEND);
          gl.blendFuncSeparate(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA, gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
          gl.depthMask(false);
        }
        if (p.laid) gl.enable(gl.POLYGON_OFFSET_FILL);
        else gl.disable(gl.POLYGON_OFFSET_FILL);
        gl.uniform1f(at.u_cut, p.cut);
        gl.uniform1f(at.u_sheer, p.sheer ? 1 : 0);
        gl.uniform1f(at.u_tinted, p.hue ? 1 : 0);
        gl.uniform1f(at.u_shines, p.shine ? 1 : p.matter ? 2 : 0);
        if (p.matter) gl.uniform2fv(at.u_matter, p.matter);
        if (p.shine) {
          gl.activeTexture(gl.TEXTURE2);
          gl.bindTexture(gl.TEXTURE_2D, p.shine);
          gl.activeTexture(gl.TEXTURE0);
        }
        gl.uniform1f(at.u_bumpy, p.bump ? (p.upright ? 2 : 1) : 0);
        if (p.bump) {
          gl.activeTexture(gl.TEXTURE3);
          gl.bindTexture(gl.TEXTURE_2D, p.bump);
          gl.activeTexture(gl.TEXTURE0);
        }
        gl.uniform1f(at.u_skin, p.skin ? p.skin.bones.length : 0);
        if (p.skin) {
          gl.activeTexture(gl.TEXTURE1);
          gl.bindTexture(gl.TEXTURE_2D, p.skin.tex);
          gl.activeTexture(gl.TEXTURE0);
        }
        ['j0', 'w0', 'j1', 'w1'].forEach((k) => feed(p.skin ? p[k] : null, at[k], 4));
        gl.uniformMatrix4fv(at.u_here, false, p.skin ? p.m : placed(p));
        gl.uniform4fv(at.u_paint, p.paint);
        gl.uniform1f(at.u_has, p.tex ? 1 : 0);
        const far = slid(p),
          lamps = far && p.glow && this.lamps(p);
        gl.uniform2fv(at.u_slide, (!p.glow && far) || [0, 0]);
        gl.uniform2fv(at.u_flow, (p.glow && far) || [0, 0]);
        gl.uniform1f(at.u_glows, lamps ? lamps.length : 0);
        (lamps || []).forEach((tex, k) => {
          gl.activeTexture(gl.TEXTURE4 + k);
          gl.bindTexture(gl.TEXTURE_2D, tex);
          gl.activeTexture(gl.TEXTURE0);
        });
        if (p.tex) gl.bindTexture(gl.TEXTURE_2D, p.tex);
        feed(p.place, at.place, 3);
        feed(p.normal, at.normal, 3);
        feed(p.uv, at.uv, 2);
        feed(lamps ? p.uv1 || p.uv : null, at.uv1, 2);
        feed(p.hue, at.tint, 3);
        if (look === 2) {
          if (!p.lines) this.wires(p);
          gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, p.lines);
          gl.drawElements(gl.LINES, p.lineCount, this.big ? gl.UNSIGNED_INT : gl.UNSIGNED_SHORT, 0);
        } else if (p.index) {
          gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, p.index);
          gl.drawElements(gl.TRIANGLES, p.count, this.big ? gl.UNSIGNED_INT : gl.UNSIGNED_SHORT, 0);
        } else gl.drawArrays(gl.TRIANGLES, 0, p.count);
      });
    gl.disable(gl.BLEND);
    gl.disable(gl.POLYGON_OFFSET_FILL);
    gl.depthMask(true);
  }
  /* Lines along every edge, made when they are first asked for. */
  wires(p?: any) {
    const gl = this.gl,
      ix = p.ix,
      n = ix ? ix.length : p.count,
      out = new Uint32Array(n * 2);
    for (let i = 0; i + 2 < n; i += 3) {
      const a = [0, 1, 2].map((k) => (ix ? ix[i + k] : i + k));
      out.set([a[0], a[1], a[1], a[2], a[2], a[0]], i * 2);
    }
    p.lines = gl.createBuffer();
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, p.lines);
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, this.big ? out : new Uint16Array(out), gl.STATIC_DRAW);
    p.lineCount = n * 2;
  }
  frame = () => {
    if (!this.parts) return;
    if (this.scene) {
      this.touched = true;
      this.around();
      this.setState({
        cam: false,
      });
      return this.draw();
    }
    this.turn = 0.7;
    this.tilt = 0.35;
    this.far = 2.7;
    this.mid = [...this.home];
    this.draw();
  };
  shot = () => {
    if (!this.parts) return '';
    this.solid = true;
    this.paint();
    const data = this.el.toDataURL('image/png').split(',')[1];
    this.solid = false;
    this.draw();
    return data;
  };
  record = () => {
    this.solid = true;
    return Film.start(this.el, () => {
      if (this.parts && !this.over) this.paint();
    }).then((f) => {
      this.film = f;
      return f;
    });
  };
  ended = (name?: any) => {
    const f = this.film;
    this.film = null;
    this.solid = false;
    this.draw();
    return f ? f.stop(name) : Promise.resolve(null);
  };
  wheel = (e?: any) => {
    e.preventDefault();
    e.stopPropagation();
    if (!this.parts) return;
    this.leave();
    this.far = Math.max(0.2, Math.min(14, this.far * Math.exp(e.deltaY * 0.0011)));
    this.draw();
  };
  down = (e?: any) => {
    e.preventDefault();
    this.el.focus();
    this.el.setPointerCapture(e.pointerId);
    this.hold = [e.clientX, e.clientY, e.button === 2 || e.shiftKey];
  };
  move = (e?: any) => {
    if (!this.hold || !this.parts) return;
    const [x, y, pan] = this.hold,
      dx = e.clientX - x,
      dy = e.clientY - y;
    if (!dx && !dy) return;
    this.leave();
    this.hold = [e.clientX, e.clientY, pan];
    if (pan) {
      const k = ((this.size * this.far) / this.el.clientHeight) * 0.8;
      this.mid = [this.mid[0] - dx * k * Math.cos(this.turn), this.mid[1] + dy * k, this.mid[2] + dx * k * Math.sin(this.turn)];
    } else {
      this.turn -= dx * 0.009;
      this.tilt = Math.max(-1.5, Math.min(1.5, this.tilt + dy * 0.009));
    }
    this.draw();
  };
  key = (e?: any) => {
    if (!this.parts || !/^Arrow|^[+=-]$/.test(e.key)) return;
    this.leave();
    const k = {
      ArrowLeft: [-0.15, 0],
      ArrowRight: [0.15, 0],
      ArrowUp: [0, 0.12],
      ArrowDown: [0, -0.12],
    }[e.key];
    if (k) {
      this.turn += k[0];
      this.tilt = Math.max(-1.5, Math.min(1.5, this.tilt + k[1]));
    } else if (e.key === '+' || e.key === '=') this.far *= 0.88;
    else if (e.key === '-') this.far *= 1.13;
    else return;
    e.preventDefault();
    this.draw();
  };
  render() {
    return (
      <div className="relative w-full h-full min-h-0">
        <canvas
          className="ex3 absolute inset-0"
          ref={this.ref}
          tabIndex={0}
          aria-label="Model. Drag or use the arrow keys to turn it."
          onPointerDown={this.down}
          onPointerMove={this.move}
          onPointerUp={() => {
            this.hold = null;
          }}
          onContextMenu={(e) => e.preventDefault()}
          onKeyDown={this.key}
          style={{
            opacity: this.state.note ? 0 : 1,
          }}
        />
        {this.empty() && !this.state.note && <div className="mbar">What this clip moves is on no shape of this model, so it stands still.</div>}
        {((this.moves && !this.empty()) || (this.scene && this.state.come >= this.props.cast.actors.length)) && !this.state.note && (
          <div className="mbar">
            <button
              className="sndp"
              type="button"
              aria-label={this.state.on ? 'Pause' : 'Play'}
              onClick={() =>
                this.setState({
                  on: !this.state.on,
                })
              }
            >
              <svg width={14} height={14} viewBox="0 0 24 24" fill="currentColor" aria-hidden={true}>
                <path d={this.state.on ? PAUSE : PLAY} />
              </svg>
            </button>
            <span className="mono" data-nt={1}>
              {clockOf(this.state.at)}
            </span>
            <input
              type="range"
              min={0}
              max={this.long}
              step={0.01}
              value={this.state.at}
              aria-label="Place in the movement"
              onChange={this.seek}
            />
            <span className="mono" data-nt={1}>
              {clockOf(this.long)}
            </span>
            {this.scene && this.scene.shots.length > 0 && (
              <button
                className={'wb' + (this.state.cam ? ' on' : '')}
                type="button"
                aria-pressed={this.state.cam}
                title="See the scene as its own cameras film it"
                onClick={() =>
                  this.state.cam
                    ? this.leave()
                    : this.setState(
                        {
                          cam: true,
                        },
                        this.draw,
                      )
                }
              >
                Scene camera
              </button>
            )}
          </div>
        )}
        {this.props.cast && this.state.come < this.props.cast.actors.length && !this.state.note && (
          <div className="mbar">
            <span>Bringing in the cast</span>
            <span className="mono" data-nt={1}>
              {this.state.come + ' / ' + this.props.cast.actors.length}
            </span>
          </div>
        )}
        {this.state.move && !this.state.note && <div className="mbar">{this.state.move}</div>}
        {this.state.note && <div className="absolute inset-0 grid place-items-center text-mid p-5 text-center">{this.state.note}</div>}
      </div>
    );
  }
}
