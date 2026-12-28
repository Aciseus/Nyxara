import type { Page } from '../lib/page';
import { LibraryPage } from './library';
import { WelcomePage } from './welcome';
import { FoldersPage } from './folders';
import { ProfilesPage } from './profiles';
import { ConflictsPage } from './conflicts';
import { GamePage } from './game';
import { SettingsPage } from './settings';
import { LogsPage } from './logs';
import { BrowsePage } from './browse';
import { RpfPage } from './rpf';

/* What each page knows and does. How it looks is in views. */
export const PAGE: Record<string, new (app: any) => Page> = {
  library: LibraryPage,
  welcome: WelcomePage,
  folders: FoldersPage,
  profiles: ProfilesPage,
  conflicts: ConflictsPage,
  game: GamePage,
  settings: SettingsPage,
  logs: LogsPage,
  browse: BrowsePage,
  rpf: RpfPage,
};
