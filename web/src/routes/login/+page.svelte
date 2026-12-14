<script lang="ts">
	import { api, errorText } from '#lib/api.ts';
	import { session, refresh } from '#lib/session.svelte.ts';

	let email = $state('');
	let password = $state('');
	let apiKey = $state('');
	let chosen = $state<'account' | 'key'>('account');
	let busy = $state(false);
	let error = $state('');
	// The server offers both ways to sign in, unless it was set up with just one.
	const canKey = $derived(session.status?.auth_mode !== 'immich');
	const canAccount = $derived(session.status?.auth_mode !== 'apikey');
	const keyMode = $derived(canKey && (!canAccount || chosen === 'key'));
	const ended = $derived(session.status?.user && !session.status.user.connected);

	async function submit(e: SubmitEvent) {
		e.preventDefault();
		busy = true;
		error = '';
		try {
			await api('/auth/login', { body: keyMode ? { api_key: apiKey } : { email, password } });
			password = '';
			apiKey = '';
			await refresh();
		} catch (err) {
			error = errorText(err);
		} finally {
			busy = false;
		}
	}
</script>

<main class="wrap narrow">
	<h2>Sign in</h2>
	{#if ended}
		<p class="lede">Your Immich connection has ended. Sign in again to carry on.</p>
	{/if}
	{#if canKey && canAccount}
		<div class="tabs" role="group" aria-label="How to sign in">
			<button type="button" aria-pressed={!keyMode} onclick={() => ((chosen = 'account'), (error = ''))}>Immich account</button>
			<button type="button" aria-pressed={keyMode} onclick={() => ((chosen = 'key'), (error = ''))}>API key</button>
		</div>
	{/if}
	{#if keyMode}
		<p class="lede">
			Paste a read-only Immich API key. Make one in Immich under Account Settings → API Keys, and give it these permissions:
			<code>user.read</code>, <code>album.read</code>, <code>asset.read</code>, <code>asset.view</code>, <code>asset.download</code>, <code>person.read</code>.
			Your Immich password is never needed.
		</p>
	{:else}
		<p class="lede">Use the email and password you use for Immich. The calendar doesn't keep your password: it asks Immich for a read-only key and uses that.</p>
	{/if}
	<form class="card" onsubmit={submit}>
		{#if keyMode}
			<label>API key <input bind:value={apiKey} type="password" required autocomplete="off" spellcheck="false" /></label>
		{:else}
			<label>Email <input bind:value={email} type="email" required autocomplete="username" /></label>
			<label>Password <input bind:value={password} type="password" required autocomplete="current-password" /></label>
		{/if}
		<div class="actions"><button class="primary" disabled={busy}>{busy ? 'Signing in…' : 'Sign in'}</button></div>
		{#if error}<p class="err" role="alert">{error}</p>{/if}
	</form>
	<p class="small">Immich: {session.status?.immich_url}</p>
</main>

<style>
	.tabs { display: flex; gap: 8px; margin: 0 0 12px; }
	.tabs button { flex: 1; padding: 8px 12px; border: 1px solid var(--line, #ccc); border-radius: 8px; background: transparent; font: inherit; cursor: pointer; }
	.tabs button[aria-pressed='true'] { background: var(--accent, #3d1d4f); color: #fff; border-color: var(--accent, #3d1d4f); }
</style>
