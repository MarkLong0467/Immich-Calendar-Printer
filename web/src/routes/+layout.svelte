<script lang="ts">
	import '../app.css';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { api, errorText } from '#lib/api.ts';
	import { session, refresh } from '#lib/session.svelte.ts';
	import type { LayoutProps } from './$types';

	let { children }: LayoutProps = $props();
	let loadError = $state('');

	$effect(() => {
		refresh().catch((e) => (loadError = errorText(e)));
	});

	// Send people to the screen their state needs: setup, then sign-in, then the app.
	const open = ['/setup', '/login'];
	const target = $derived.by(() => {
		const s = session.status;
		if (!s) return null;
		const path = page.url.pathname;
		if (!s.setup_done) return path === '/setup' ? null : '/setup';
		if (!s.user || !s.user.connected) return path === '/login' ? null : '/login';
		return open.includes(path) ? '/' : null;
	});
	$effect(() => {
		if (target) goto(target, { replaceState: true });
	});

	async function signOut() {
		await api('/auth/logout', { method: 'POST' });
		await refresh();
	}

	const nav = [
		['/', 'Calendars'],
		['/dates', 'Key dates'],
		['/settings', 'Settings']
	];
	const current = (href: string) => (href === '/' ? page.url.pathname === '/' || page.url.pathname.startsWith('/projects') : page.url.pathname.startsWith(href));
</script>

<svelte:head>
	<title>Kinfolio</title>
</svelte:head>

<header class:tuck={page.route.id === '/projects/[id]'}>
	<a class="brand" href="/">Kinfolio</a>
	{#if session.status?.user?.connected}
		<nav aria-label="Main">
			{#each nav as [href, label] (href)}
				<a {href} aria-current={current(href) ? 'page' : undefined}>{label}</a>
			{/each}
		</nav>
		<span class="who">{session.status.user.name} <button class="out" onclick={signOut}>Sign out</button></span>
	{/if}
</header>

{#if loadError}
	<main class="wrap"><p class="err">{loadError}</p></main>
{:else if session.status && !target}
	{@render children()}
{/if}

<style>
	header { background: var(--plum); color: #fff; padding: 14px max(5vw, 16px); display: flex; flex-wrap: wrap; align-items: center; gap: 8px 28px; }
	/* The editor needs the whole of a phone's screen; it has its own way back. */
	.tuck { padding-inline: 28px; }
	@media (max-width: 1180px) { .tuck { padding-inline: 16px; } }
	@media (max-width: 900px) { .tuck { display: none; } }
	.brand { font: 26px 'DM Serif Display', Georgia, serif; color: #fff; text-decoration: none; }
	nav { display: flex; gap: 4px; flex-wrap: wrap; }
	nav a { color: #e6d9ee; text-decoration: none; padding: 6px 12px; border-radius: 99px; font-weight: 600; }
	nav a:hover { color: #fff; background: rgba(255, 255, 255, 0.1); }
	nav a[aria-current='page'] { background: rgba(255, 255, 255, 0.18); color: #fff; }
	.who { margin-left: auto; color: #e6d9ee; font-size: 15px; display: flex; align-items: center; gap: 10px; }
	.out { min-height: 36px; background: none; color: #fff; border-color: rgba(255, 255, 255, 0.35); font-size: 14px; }
	.out:hover { border-color: #fff; }
</style>
