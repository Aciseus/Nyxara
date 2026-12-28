import { api } from '../lib/api';

/* Pictures and films of a canvas. A film goes to the program in pieces while it is recorded, so a long one never fills the memory. */
export const base64 = (blob?: any) =>
  new Promise((ok, no) => {
    const r = new FileReader();
    r.onload = () => ok(String(r.result).split(',')[1] || '');
    r.onerror = () => no(new Error('The video could not be kept.'));
    r.readAsDataURL(blob);
  });
export const FILMS = ['video/mp4;codecs=avc1.640028', 'video/mp4;codecs=vp9', 'video/mp4;codecs=av01.0.08M.08', 'video/mp4'];
export class Film {
  [key: string]: any;
  /* Starts at once. `draw` is called for every picture, because a canvas that nobody paints gives an empty film. */
  static async start(canvas?: any, draw?: any) {
    const kind = window.MediaRecorder && FILMS.find((k) => MediaRecorder.isTypeSupported(k));
    if (!kind) throw new Error('This computer can’t record videos.');
    const film = new Film();
    film.number = await api('film_start');
    film.sent = Promise.resolve();
    film.since = performance.now();
    film.on = true;
    film.stream = canvas.captureStream(60);
    film.tape = new MediaRecorder(film.stream, {
      mimeType: kind,
      videoBitsPerSecond: 16e6,
    });
    film.tape.ondataavailable = (e) => {
      if (e.data.size) film.sent = film.sent.then(() => base64(e.data)).then((text) => api('film_part', film.number, text));
    };
    film.over = new Promise((ok) => {
      film.tape.onstop = ok;
    });
    film.tape.start(1000);
    const step = () => {
      if (film.on) {
        draw();
        requestAnimationFrame(step);
      }
    };
    step();
    return film;
  }
  get seconds() {
    return Math.floor((performance.now() - this.since) / 1000);
  }
  /* Ends it, and asks for the folder. Gives what was saved, or nothing when the person changed their mind. */
  async stop(name?: any, keep?: any) {
    this.on = false;
    if (this.tape.state !== 'inactive') this.tape.stop();
    await this.over;
    this.stream.getTracks().forEach((t) => t.stop());
    let bad = null;
    await this.sent.catch((why) => {
      bad = why;
    });
    const done = await api('film_end', this.number, name, keep !== false && !bad);
    if (bad) throw bad;
    return done;
  }
}
export const clockOf = (s?: any) => Math.floor(s / 60) + ':' + String(Math.floor(s % 60)).padStart(2, '0');
