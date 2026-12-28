import { Component, type CSSProperties } from 'react';
import { at } from './api';

/** Words with values between them as one text, so that a sentence can be translated as a whole. */
export const str = (words: TemplateStringsArray, ...values: any[]) =>
  words.reduce((all, word, i) => all + (values[i - 1] == null || values[i - 1] === false ? '' : values[i - 1]) + word);

export const keyOf = (item: any, i: number) => (item && item.key !== undefined ? item.key : i);

type CoverProps = { art?: string; className?: string; width?: string; height?: string; style?: CSSProperties; 'aria-hidden'?: any };

/* A mod's own picture. One that has none shows the first letters of its name, and nothing made up. */
export class Cover extends Component<CoverProps, { bad: string }> {
  state = { bad: '' };

  render() {
    const { art, className = '', width, height, style } = this.props;
    const text = art && art[0] === '=' ? art.slice(1) : '';
    const size = { width: width && !width.endsWith('%') ? +width : width, height: height ? +height : undefined };
    if (art && !text && art[0] !== '=' && this.state.bad !== art)
      return (
        <img
          src={at(art)}
          alt=""
          className={`object-cover block ${className}`}
          draggable={false}
          loading="lazy"
          decoding="async"
          style={{ ...style, ...size }}
          onError={() => this.setState({ bad: art })}
        />
      );
    const words = text
      .replace(/([a-z])([A-Z])/g, '$1 $2')
      .split(/[^\p{L}\p{N}]+/u)
      .filter(Boolean);
    const letters = words.length > 1 ? words[0][0] + words[1][0] : (words[0] || '').slice(0, 2);
    return (
      <div aria-hidden data-nt={1} className={`cov ${className}`} style={{ ...style, ...size }}>
        <span>{letters.toUpperCase()}</span>
      </div>
    );
  }
}
