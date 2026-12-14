<script lang="ts">
	import { api, errorText } from '#lib/api.ts';
	import { session, refresh } from '#lib/session.svelte.ts';

	let code = $state('');
	let url = $state(session.status?.prefill_url || 'http://immich_server:2283');
	let busy = $state(false);
	let error = $state('');
	let checked = $state('');

	async function send(save: boolean) {
		busy = true;
		error = '';
		checked = '';
		try {
			const r = await api<{ version: string }>('/setup', { body: { immich_url: url, code, save } });
			checked = `Found Immich ${r.version}.`;
			if (save) await refresh();
		} catch (e) {
			error = errorText(e);
		} finally {
			busy = false;
		}
	}
</script>

<main class="wrap narrow">
	<h2>Set up the calendar</h2>
	<p class="lede">This is a one-off step. Tell the calendar where your Immich server is, so it can show your photos.</p>
	<form
		class="card"
		onsubmit={(e) => {
			e.preventDefault();
			send(true);
		}}
	>
		<label>
			Setup code
			<input bind:value={code} required autocomplete="off" placeholder="ABCD-1234" />
		</label>
		<p class="small">It's printed in the container log. Run <code>docker logs kinfolio</code> on the server to see it.</p>

		<label>
			Immich address
			<input bind:value={url} required type="url" inputmode="url" />
		</label>
		<p class="small">
			If the calendar runs on the same server as Immich, use Immich's container name, such as <code>http://immich_server:2283</code>. Otherwise use the address you open Immich with.
		</p>

		<div class="actions">
			<button type="button" disabled={busy} onclick={() => send(false)}>Check address</button>
			<button class="primary" disabled={busy}>Save and continue</button>
		</div>
		{#if checked}<p class="ok" role="status">{checked}</p>{/if}
		{#if error}<p class="err" role="alert">{error}</p>{/if}
	</form>
</main>
