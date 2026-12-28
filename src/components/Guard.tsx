import { Component, type ReactNode } from 'react';
import { LANGS, Speaker } from '../lib/words';

/* If a part of the page fails, the window says so and can be opened again, instead of staying empty. */
export class Guard extends Component<{ children: ReactNode; tell: (text: string) => void }, { failed: boolean }> {
  state = { failed: false };
  static getDerivedStateFromError() {
    return { failed: true };
  }
  componentDidCatch(why: any, info: any) {
    this.props.tell(((why && why.stack) || why) + (info.componentStack || ''));
  }
  render() {
    if (!this.state.failed) return this.props.children;
    // the page that translates everything is gone
    const lang = LANGS.find((one) => one[2] === document.documentElement.lang) || LANGS[0],
      say = (text: string) => new Speaker(lang[0]).say(text);
    return (
      <main className="guard" role="alert" data-tauri-drag-region>
        <h1>{say('This page stopped working')}</h1>
        <p>{say('Your mods and settings are safe. What happened is in the log.')}</p>
        <button type="button" onClick={() => location.reload()} autoFocus>
          {say('Open it again')}
        </button>
      </main>
    );
  }
}
