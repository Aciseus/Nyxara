import { Channel, convertFileSrc, invoke } from '@tauri-apps/api/core';
import { COMMANDS, type Command } from './commands';

/* The only way from the window to the program: named calls with plain data, and events back. */
type Told = { name: string; data: any };
const heard: Record<string, (data: any) => void> = {};

/** `api('rpf_list', 'vehicles', 'coupe')` calls the command of that name in src-tauri/src/commands. */
export const api = (name: Command, ...args: any[]): Promise<any> => {
  const given: Record<string, unknown> = {};
  COMMANDS[name].forEach((key, i) => {
    if (args[i] !== undefined) given[key] = args[i];
  });
  return invoke(name, given);
};

api.on = (name: string, then: (data: any) => void) => {
  heard[name] = then;
};

/** Opens the channel that the program tells its news on, in the order it happens. */
api.start = () => {
  const news = new Channel<Told>();
  news.onmessage = ({ name, data }) => heard[name]?.(data);
  return invoke('listen', { news });
};

/* Pictures of mods and pieces of the game come from the program under an address of their own, not through calls. */
const LIVE = convertFileSrc('', 'nyxara');
export const at = (path: any) => (/^(live|cover|pic|face|view|art)\//.test(path || '') ? LIVE + path : path);
