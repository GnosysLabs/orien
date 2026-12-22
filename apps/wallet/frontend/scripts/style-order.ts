import type { Plugin, ViteDevServer } from 'vite';

/** A component's own <style>, which Vite serves as a file of its own. */
const STYLE = /^(.+\.svelte)\?(?=.*\bsvelte\b)(?=.*\btype=style\b)/;

/**
 * Vite plugin, dev servers only (Live too): a component is always compiled before its styles are served.
 *
 * vite-plugin-svelte only knows a component's styles once it has compiled the component. Asked for them
 * sooner, as an open window does when the server has just restarted (new texts restart it), it lets Vite
 * serve the whole .svelte file as CSS instead, and Vite keeps that copy. The browser then drops the first
 * rule and applies the rest to every screen: paddings vanish and pieces of one component land on another.
 */
export function styleOrder(): Plugin {
  let server: ViteDevServer;
  return {
    name: 'orien-style-order',
    apply: 'serve',
    enforce: 'pre',
    configureServer(started) { server = started; },
    load: {
      order: 'pre',
      async handler(id) {
        const component = STYLE.exec(id)?.[1];
        // Already compiled, this answers from Vite's cache.
        if (component) await server.environments.client.transformRequest(component);
        return null;
      },
    },
  };
}
