import { readFileSync } from 'node:fs';

const SCRIPT = readFileSync(new URL('../src-tauri/google-frame.js', import.meta.url), 'utf8');

/** A page shaped like Google's embed, the map first under `.gm-style`, running the app's frame script. */
export const googleStandIn = () =>
  `<!doctype html><style>html,body,.gm-style,.gm-style>div{margin:0;width:100%;height:100%}</style><div class="gm-style"><div></div></div><script>${SCRIPT}</script>`;
