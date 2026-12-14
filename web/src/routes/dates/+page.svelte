<script lang="ts">
	import { api, errorText, KINDS, MONTHS, type KeyDate, type Kind } from '#lib/api.ts';
	import DateDialog from '#lib/DateDialog.svelte';

	const kindLabel = (k: Kind) => KINDS.find((x) => x[0] === k)?.[1] ?? k;

	let dates = $state<KeyDate[]>([]);
	let loaded = $state(false);
	let search = $state('');
	let error = $state('');
	let notice = $state('');

	// The date being changed (no id: a new one).
	let open = $state<{ id: string | null } | null>(null);

	async function load() {
		try {
			dates = await api<KeyDate[]>('/dates');
		} catch (e) {
			error = errorText(e);
		}
		loaded = true;
	}
	$effect(() => {
		load();
	});

	const filtered = $derived(dates.filter((d) => d.name.toLowerCase().includes(search.trim().toLowerCase())));
	const byMonth = $derived(MONTHS.map((m, i) => ({ name: m, items: filtered.filter((d) => d.month === i + 1) })).filter((g) => g.items.length));

	async function remove(d: KeyDate) {
		if (!confirm(`Delete "${d.name}"?`)) return;
		await api(`/dates/${d.id}`, { method: 'DELETE' });
		await load();
	}

	async function importFile(e: Event) {
		const input = e.currentTarget as HTMLInputElement;
		const file = input.files?.[0];
		if (!file) return;
		notice = '';
		error = '';
		try {
			const r = await api<{ added: number; skipped: number }>('/dates/import', { raw: await file.text() });
			notice = `Added ${r.added} date${r.added === 1 ? '' : 's'}.` + (r.skipped ? ` Skipped ${r.skipped} that were already here or not valid.` : '');
			await load();
		} catch (err) {
			error = errorText(err);
		}
		input.value = '';
	}

	const when = (d: KeyDate) => `${d.day} ${MONTHS[d.month - 1].slice(0, 3)}`;
</script>

<main class="wrap">
	<div class="top">
		<div>
			<h2>Key dates</h2>
			<p class="lede">Birthdays, anniversaries and other dates that go on every calendar. Ages and years are worked out for each calendar's year.</p>
		</div>
		<div class="actions">
			<button class="primary" onclick={() => (open = { id: null })}>Add a date</button>
			<label class="button file">Import<input type="file" accept=".json,.csv,text/csv,application/json" onchange={importFile} /></label>
			<a class="button" href="/api/dates/export" download>Export</a>
		</div>
	</div>
	{#if notice}<p class="ok" role="status">{notice}</p>{/if}
	{#if error}<p class="err" role="alert">{error}</p>{/if}

	<section>
		<label>Search <input type="search" bind:value={search} placeholder="Name" /></label>
		{#if loaded && !dates.length}
			<p class="empty">No dates yet. Add one, or import a file saved from the old calendar maker. CSV files need the columns name, type, day, month, year.</p>
		{:else if loaded && !filtered.length}
			<p class="empty">Nothing matches "{search}".</p>
		{/if}
		{#each byMonth as g (g.name)}
			<h4 class="mhead">{g.name}</h4>
			{#each g.items as d (d.id)}
				<div class="item" class:off={!d.show}>
					<span class="dot" style:background={d.colour ?? 'var(--line)'}></span>
					<span class="when">{when(d)}</span>
					<span class="what">
						{d.name}
						<small>
							{kindLabel(d.kind)}{d.start_year ? ` · ${d.start_year}` : ''}{d.show ? '' : ' · not shown'}{d.overrides.length ? ` · changed for ${d.overrides.map((o) => o.year).join(', ')}` : ''}
						</small>
					</span>
					<span class="b">
						<button class="quiet" onclick={() => (open = { id: d.id })} aria-label="Edit {d.name}">Edit</button>
						<button class="quiet danger" onclick={() => remove(d)} aria-label="Delete {d.name}">Delete</button>
					</span>
				</div>
			{/each}
		{/each}
	</section>
</main>

{#if open}
	<DateDialog date={dates.find((d) => d.id === open?.id) ?? null} onsaved={load} onclose={() => (open = null)} />
{/if}

<style>
	.top { display: flex; flex-wrap: wrap; justify-content: space-between; align-items: flex-end; gap: 12px; }
	section { max-width: 860px; }
	.mhead { font: 700 14px Figtree, sans-serif; color: var(--mute); margin: 18px 0 4px; padding-bottom: 4px; border-bottom: 1px solid var(--line); }
	.item { display: grid; grid-template-columns: 12px 56px minmax(0, 1fr) auto; gap: 10px; align-items: center; padding: 6px 4px; border-bottom: 1px solid var(--line); }
	.item.off .what, .item.off .when { opacity: 0.55; }
	.dot { width: 10px; height: 10px; border-radius: 50%; }
	.when { font-weight: 700; white-space: nowrap; font-variant-numeric: tabular-nums; }
	.what small { display: block; color: var(--mute); font-size: 13px; }
	.b { display: flex; gap: 4px; }
	.b button { min-height: 40px; padding: 0 10px; font-size: 14px; }
	.empty { color: var(--mute); padding: 20px 4px; }
</style>
