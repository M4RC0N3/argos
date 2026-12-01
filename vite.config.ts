import { sveltekit } from '@sveltejs/kit/vite';
import { configDefaults, defineConfig } from 'vitest/config';

/** A test that mounts a component: in jsdom, on Svelte's client build, as in the window. */
const MOUNTED = 'tests/**/*.svelte.test.ts';

export default defineConfig({
	plugins: [sveltekit()],
	// The dev server runs inside the frontend container; the port is published on loopback only.
	server: { host: '0.0.0.0', port: 5185, strictPort: true },
	build: { sourcemap: false },
	test: {
		projects: [
			{
				extends: true,
				test: {
					name: 'unit',
					include: ['tests/**/*.test.ts', 'src/**/*.test.ts'],
					exclude: [...configDefaults.exclude, MOUNTED]
				}
			},
			{
				extends: true,
				resolve: { conditions: ['browser'] },
				test: { name: 'mounted', include: [MOUNTED], environment: 'jsdom' }
			}
		]
	}
});
