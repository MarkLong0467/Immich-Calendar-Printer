<script lang="ts">
	import { goto } from '$app/navigation';
	import { api, errorText } from '#lib/api.ts';
	import { session, refresh } from '#lib/session.svelte.ts';

	let region = $state(session.status?.region ?? 'us');
	let url = $state(session.status?.immich_url ?? '');
	let safeMm = $state(session.status?.margins.safe_mm ?? 10);
	let bindMm = $state(session.status?.margins.bind_safe_mm ?? 22);
	let msg = $state('');
	let error = $state('');

	async function run(f: () => Promise<string>) {
		msg = '';
		error = '';
		try {
			msg = await f();
		} catch (e) {
			error = errorText(e);
		}
	}

	const saveRegion = () =>
		run(async () => {
			await api('/settings', { method: 'PUT', body: { region } });
			await refresh();
			return 'Saved. Calendars now use these holidays.';
		});

	const saveMargins = () =>
		run(async () => {
			await api('/settings', { method: 'PUT', body: { safe_mm: safeMm, bind_safe_mm: bindMm } });
			await refresh();
			return 'Saved. New previews and PDFs use these margins.';
		});

	const saveUrl = () =>
		run(async () => {
			if (url !== session.status?.immich_url && !confirm('Changing to a different Immich server signs everyone out of Immich. Carry on?')) return '';
			const r = await api<{ version: string }>('/setup', { body: { immich_url: url, save: true } });
			await refresh();
			return `Saved. Found Immich ${r.version}.`;
		});

	async function disconnect() {
		if (!confirm('Forget your Immich connection? You can sign in again at any time.')) return;
		await run(async () => {
			await api('/auth/disconnect', { method: 'POST' });
			await refresh();
			goto('/login');
			return '';
		});
	}
</script>

<main class="wrap narrow">
	<h2>Settings</h2>

	<h3>Holidays</h3>
	<div class="card">
		<label>
			Which holidays to print
			<select bind:value={region} onchange={saveRegion}>
				<option value="us">United States (federal holidays)</option>
				<option value="england-wales">United Kingdom: England and Wales</option>
				<option value="scotland">United Kingdom: Scotland</option>
				<option value="northern-ireland">United Kingdom: Northern Ireland</option>
			</select>
		</label>
	</div>

	<h3>Print margins</h3>
	<form
		class="card"
		onsubmit={(e) => {
			e.preventDefault();
			saveMargins();
		}}
	>
		<p class="small">Printers ask for words and dates to stay a set distance inside the page edge, and further from the binding. Their preview usually shows this as a guide line. Photos and backgrounds still run to the edge.</p>
		<div class="two">
			<label>From the edges (mm) <input type="number" bind:value={safeMm} min="0" max="40" step="0.5" required /></label>
			<label>From the binding (mm) <input type="number" bind:value={bindMm} min="0" max="60" step="0.5" required /></label>
		</div>
		<div class="actions"><button>Save margins</button> <button type="button" class="quiet" onclick={() => ((safeMm = 10), (bindMm = 22), saveMargins())}>Use the usual 10 and 22 mm</button></div>
	</form>

	<h3>Immich</h3>
	<form
		class="card"
		onsubmit={(e) => {
			e.preventDefault();
			saveUrl();
		}}
	>
		<label>Immich address <input bind:value={url} type="url" required /></label>
		<div class="actions"><button>Save address</button></div>
	</form>

	<h3>Your account</h3>
	<div class="card">
		<p>Signed in as {session.status?.user?.name} ({session.status?.user?.email}).</p>
		<p class="small">
			Disconnecting makes the calendar forget its read-only key for your Immich account and signs you out on every device. The key is removed from Immich next time you sign in, or you can remove it yourself in Immich under Account Settings → API Keys. If you signed in with your own API key, it stays in Immich until you delete it there.
		</p>
		<div class="actions"><button class="danger" onclick={disconnect}>Disconnect from Immich</button></div>
	</div>

	{#if msg}<p class="ok" role="status">{msg}</p>{/if}
	{#if error}<p class="err" role="alert">{error}</p>{/if}
</main>

<style>
	.two { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 12px; }
	@media (max-width: 480px) { .two { grid-template-columns: minmax(0, 1fr); } }
</style>
