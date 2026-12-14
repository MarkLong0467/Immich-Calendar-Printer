<script lang="ts">
	import { goto } from '$app/navigation';
	import { api, errorText, type Project } from '#lib/api.ts';

	let projects = $state<Project[]>([]);
	let loaded = $state(false);
	let error = $state('');

	async function load() {
		try {
			projects = await api<Project[]>('/projects');
		} catch (e) {
			error = errorText(e);
		}
		loaded = true;
	}
	$effect(() => {
		load();
	});

	async function act(f: () => Promise<Project | void>) {
		error = '';
		try {
			const p = await f();
			if (p) goto(`/projects/${p.id}`);
			else await load();
		} catch (e) {
			error = errorText(e);
		}
	}

	const create = () => act(() => api<Project>('/projects', { body: {} }));
	const copy = (p: Project) => act(() => api<Project>(`/projects/${p.id}/copy`, { body: {} }));
	const remove = (p: Project) =>
		act(async () => {
			if (confirm(`Delete "${p.name}" and its PDFs? Your photos in Immich aren't touched.`)) await api(`/projects/${p.id}`, { method: 'DELETE' });
		});

	const date = (s: string) => new Date(s).toLocaleDateString('en-GB', { day: 'numeric', month: 'short', year: 'numeric' });
</script>

<main class="wrap">
	<div class="top">
		<div>
			<h2>Calendars</h2>
			<p class="lede">Make a 13-page wall calendar with your key dates and photos from Immich, then download a PDF to send to a printer.</p>
		</div>
		<button class="primary" onclick={create}>New calendar</button>
	</div>
	{#if error}<p class="err" role="alert">{error}</p>{/if}

	{#if loaded && !projects.length}
		<div class="card empty">
			<p>No calendars yet.</p>
			<p class="small">Tip: add your family's birthdays under <a href="/dates">Key dates</a> first; they appear on every calendar.</p>
		</div>
	{/if}

	<div class="list">
		{#each projects as p (p.id)}
			<article class="card">
				<a class="name" href="/projects/{p.id}"><span class="year">{p.year}</span>{p.name}</a>
				<p class="small">{p.paper} · {p.photos ?? 0} of 13 pages have photos · changed {date(p.updated_at)}</p>
				{#if p.last_render?.stale}
					<p class="stale">The PDF from {date(p.last_render.at)} is out of date. <a href="/projects/{p.id}/print">Make a new one</a></p>
				{/if}
				<div class="actions">
					<a class="button primary" href="/projects/{p.id}">Open</a>
					{#if p.last_render}<a class="button" href="/api/renders/{p.last_render.id}/pdf">{p.last_render.stale ? 'Download old PDF' : 'Download PDF'}</a>{/if}
					<button onclick={() => copy(p)}>Copy for {p.year + 1}</button>
					<button class="quiet danger" onclick={() => remove(p)}>Delete</button>
				</div>
			</article>
		{/each}
	</div>
</main>

<style>
	.top { display: flex; flex-wrap: wrap; justify-content: space-between; align-items: flex-end; gap: 12px; }
	.list { display: grid; grid-template-columns: repeat(auto-fill, minmax(320px, 1fr)); gap: 16px; margin-top: 8px; }
	.name { font: 26px 'DM Serif Display', Georgia, serif; text-decoration: none; display: block; }
	.year { color: var(--bad); margin-right: 10px; }
	.stale { margin: 6px 0 0; font-size: 14px; font-weight: 600; color: var(--bad); }
	.empty { max-width: 560px; }
</style>
