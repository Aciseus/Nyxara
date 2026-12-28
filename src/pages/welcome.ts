import { Page } from '../lib/page';

export /* ---------------------------------------------------------------- Notice at the start */
class WelcomePage extends Page {
  [key: string]: any;
  constructor(app?: any) {
    super(app, {
      ok: false,
    });
  }
  vals() {
    const A = this.app,
      go = () => {
        A.quiet('set_options', {
          agreed: true,
        });
      };
    this.accept = go;
    return {
      ok: this.state.ok,
      no: !this.state.ok,
      tick: () =>
        this.setState({
          ok: !this.state.ok,
        }),
      agree: (e) => {
        e.preventDefault();
        e.stopPropagation();
        go();
        const g = this.s.game;
        if (g.ready || g.mods) return A.go('library');
        A.page('folders').first = true;
        A.go('folders');
      },
    };
  }
}
