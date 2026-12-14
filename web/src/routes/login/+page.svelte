<script lang="ts">
	import { api, errorText } from '#lib/api.ts';
	import { session, refresh } from '#lib/session.svelte.ts';

	let email = $state('');
	let password = $state('');
	let apiKey = $state('');
	let busy = $state(false);
	let error = $state('');
	const keyMode = $derived(session.status?.auth_mode === 'apikey');
	const ended = $derived(session.status?.user && !session.status.user.connected);

	async function submit(e: SubmitEvent) {
		e.preventDefault();
		busy = true;
		error = '';
		try {
			await api('/auth/login', { body: keyMode ? { api_key: apiKey } : { email, password } });
			password = '';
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
	{:else if keyMode}
		<p class="lede">Paste an Immich API key. Make one in Immich under Account Settings → API Keys.</p>
	{:else}
		<p class="lede">Use the email and password you use for Immich. The calendar doesn't keep your password: it asks Immich for a read-only key and uses that.</p>
	{/if}
	<form class="card" onsubmit={submit}>
		{#if keyMode}
			<label>API key <input bind:value={apiKey} required autocomplete="off" /></label>
		{:else}
			<label>Email <input bind:value={email} type="email" required autocomplete="username" /></label>
			<label>Password <input bind:value={password} type="password" required autocomplete="current-password" /></label>
		{/if}
		<div class="actions"><button class="primary" disabled={busy}>{busy ? 'Signing in…' : 'Sign in'}</button></div>
		{#if error}<p class="err" role="alert">{error}</p>{/if}
	</form>
	<p class="small">Immich: {session.status?.immich_url}</p>
</main>
