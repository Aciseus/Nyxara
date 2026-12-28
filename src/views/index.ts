import type { ComponentType } from 'react';
import type { Shown } from '../lib/page';
import { Browse } from './Browse';
import { Conflicts } from './Conflicts';
import { Empty } from './Empty';
import { Folders } from './Folders';
import { Game } from './Game';
import { Install } from './Install';
import { Library } from './Library';
import { Logs } from './Logs';
import { Over } from './Over';
import { Profiles } from './Profiles';
import { Rail } from './Rail';
import { Rpf } from './Rpf';
import { Settings } from './Settings';
import { Side } from './Side';
import { Symbols } from './Symbols';
import { Welcome } from './Welcome';

export const VIEWS: Record<string, ComponentType<Shown>> = {
  browse: Browse,
  conflicts: Conflicts,
  empty: Empty,
  folders: Folders,
  game: Game,
  install: Install,
  library: Library,
  logs: Logs,
  over: Over,
  profiles: Profiles,
  rail: Rail,
  rpf: Rpf,
  settings: Settings,
  side: Side,
  symbols: Symbols,
  welcome: Welcome,
};
