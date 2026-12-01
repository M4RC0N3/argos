import adapter from '@sveltejs/adapter-static';
import { vitePreprocess } from '@sveltejs/vite-plugin-svelte';

/** @type {import('@sveltejs/kit').Config} */
const config = {
	preprocess: vitePreprocess(),
	kit: {
		// The adapter empties its output folder first, and a bind-mount point cannot be removed:
		// the container mounts ./build and the build lands one level below it (as in Janus).
		adapter: adapter({
			pages: 'build/ui',
			assets: 'build/ui',
			fallback: 'index.html'
		})
	}
};

export default config;
