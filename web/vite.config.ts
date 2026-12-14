import adapter from '@sveltejs/adapter-static';
import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig } from 'vite';

export default defineConfig({
	plugins: [
		sveltekit({
			compilerOptions: {
				runes: ({ filename }) =>
					filename.split(/[/\\]/).includes('node_modules') ? undefined : true
			},
			// SPA: the Rust server serves index.html for any path it doesn't know.
			adapter: adapter({ fallback: 'index.html' })
		})
	],
	// `npm run dev` talks to `cargo run` on :8080.
	server: { proxy: { '/api': 'http://localhost:8080' } }
});
