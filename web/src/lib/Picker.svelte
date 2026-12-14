<script lang="ts">
	import { tick } from 'svelte';
	import { api, errorText, MONTHS, type Asset } from './api';

	let { year, page, slot = null, onpick, onclose }: { year: number; page: number; slot?: number | null; onpick: (a: Asset) => void; onclose: () => void } = $props();

	let dlg: HTMLDialogElement;
	let albums = $state<{ id: string; name: string; count: number }[]>([]);
	let people = $state<{ id: string; name: string }[]>([]);
	// Default suggestion: the same month last year (or any month for the cover).
	// The dialog is remounted on each open, so taking the starting values once is right.
	let albumId = $state('');
	let personId = $state('');
	// svelte-ignore state_referenced_locally
	let month = $state(page > 0 ? page : 0);
	// svelte-ignore state_referenced_locally
	let fromYear = $state(year - 1);
	let words = $state('');
	let items = $state<Asset[]>([]);
	let next = $state<number | null>(null);
	let loading = $state(false);
	let error = $state('');
	let more = $state<HTMLDivElement>();
	let latest = 0; // only the newest request may change the list
	let jumping = $state(false); // loading everything so we can land on the last photo

	$effect(() => {
		dlg.showModal();
		api<typeof albums>('/immich/albums').then((a) => (albums = a.sort((x, y) => x.name.localeCompare(y.name)))).catch(() => {});
		api<typeof people>('/immich/people').then((p) => (people = p.sort((x, y) => x.name.localeCompare(y.name)))).catch(() => {});
		search(1);
	});

	// Load the next batch as the bottom of the list comes near. The observer is rebuilt after
	// every load, so it carries on by itself while the bottom is still in view.
	$effect(() => {
		if (!more || !next || loading || error || jumping) return;
		const p = next;
		const io = new IntersectionObserver(
			(seen) => {
				if (!seen.some((e) => e.isIntersecting)) return;
				io.disconnect();
				search(p);
			},
			{ root: dlg, rootMargin: '0px 0px 900px 0px' }
		);
		io.observe(more);
		return () => io.disconnect();
	});

	function range(): { taken_after?: string; taken_before?: string } {
		if (!fromYear) return {};
		const iso = (y: number, m: number) => new Date(Date.UTC(y, m, 1)).toISOString();
		return month ? { taken_after: iso(fromYear, month - 1), taken_before: iso(fromYear, month) } : { taken_after: iso(fromYear, 0), taken_before: iso(fromYear + 1, 0) };
	}

	async function search(p: number) {
		const mine = ++latest;
		loading = true;
		error = '';
		if (p === 1) {
			next = null;
			jumping = false;
		}
		try {
			const body = words.trim() ? { query: words, page: p } : { album_id: albumId || null, person_id: personId || null, ...range(), page: p };
			const r = await api<{ items: Asset[]; next_page: number | null }>('/immich/search', { body });
			if (mine !== latest) return; // the filters changed while this was on its way
			if (p === 1) {
				items = r.items;
				dlg.scrollTop = 0;
			} else {
				const have = new Set(items.map((a) => a.id));
				items = [...items, ...r.items.filter((a) => !have.has(a.id))];
			}
			next = r.next_page;
		} catch (e) {
			if (mine === latest) error = errorText(e);
		} finally {
			if (mine === latest) loading = false;
		}
	}

	// The list only holds what has been loaded, so fetch the rest first, then scroll to the end.
	async function toBottom() {
		if (jumping) {
			jumping = false; // pressed again: stop
			return;
		}
		jumping = true;
		while (jumping && next && !error) {
			if (loading) await new Promise((r) => setTimeout(r, 100));
			else await search(next);
		}
		const arrived = jumping && !error;
		jumping = false;
		if (arrived) {
			await tick();
			dlg.scrollTop = dlg.scrollHeight;
		}
	}

	const takenOn = (a: Asset) => (a.taken ? new Date(a.taken).toLocaleDateString('en-GB', { day: 'numeric', month: 'short', year: 'numeric' }) : '');
</script>

<dialog bind:this={dlg} onclose={() => ((jumping = false), onclose())} aria-labelledby="picker-title">
	<div class="dialog-head">
		<h3 id="picker-title">Choose {slot === null ? 'a photo' : `photo ${slot + 1}`} for {page === 0 ? 'the cover' : MONTHS[page - 1]}</h3>
		<button class="quiet" onclick={() => dlg.close()}>Close</button>
	</div>
	<form
		class="filters"
		onsubmit={(e) => {
			e.preventDefault();
			search(1);
		}}
	>
		<label>
			Album
			<select bind:value={albumId} disabled={!!words.trim()}>
				<option value="">Any album</option>
				{#each albums as a (a.id)}<option value={a.id}>{a.name} ({a.count})</option>{/each}
			</select>
		</label>
		<label>
			Person
			<select bind:value={personId} disabled={!!words.trim()}>
				<option value="">Anyone</option>
				{#each people as p (p.id)}<option value={p.id}>{p.name}</option>{/each}
			</select>
		</label>
		<label>
			Month
			<select bind:value={month} disabled={!!words.trim()}>
				<option value={0}>Any month</option>
				{#each MONTHS as m, i (m)}<option value={i + 1}>{m}</option>{/each}
			</select>
		</label>
		<label>
			Year
			<input type="number" bind:value={fromYear} min="1900" max="2199" disabled={!!words.trim()} placeholder="Any" />
		</label>
		<label class="wide">
			Or describe it
			<input type="search" bind:value={words} placeholder="beach at sunset, birthday cake…" />
		</label>
		<button class="primary">Search</button>
	</form>
	{#if error}<p class="err" role="alert">{error}</p>{/if}

	<div class="grid">
		{#each items as a (a.id)}
			<button class="ph" onclick={() => (dlg.close(), onpick(a))} title={a.file_name}>
				<img src="/api/immich/thumb/{a.id}" alt={a.file_name} loading="lazy" />
				<span>{takenOn(a)}</span>
			</button>
		{/each}
	</div>
	{#if !loading && !items.length && !error}
		<p class="small">No photos match. Try another month, a different year, or "Any album".</p>
	{/if}
	<div class="actions" bind:this={more}>
		{#if loading}<span class="small">Loading…</span>{/if}
		{#if error && next && !loading}<button onclick={() => search(next!)}>Try again</button>{/if}
	</div>
	{#if items.length}
		<div class="jump">
			<button type="button" onclick={() => ((jumping = false), (dlg.scrollTop = 0))}>↑ Top</button>
			<button type="button" onclick={toBottom}>{jumping ? `Loading all… ${items.length} so far (stop)` : '↓ Bottom'}</button>
		</div>
	{/if}
</dialog>

<style>
	.filters { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)) ; gap: 0 10px; align-items: end; }
	.filters .wide { grid-column: span 3; }
	.filters button { margin-top: 12px; }
	@media (max-width: 640px) { .filters { grid-template-columns: repeat(2, minmax(0, 1fr)); } .filters .wide { grid-column: span 2; } }
	.grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(140px, 1fr)); gap: 8px; margin-top: 14px; }
	.ph { padding: 0; aspect-ratio: 1; overflow: hidden; position: relative; border-radius: 8px; }
	.ph:hover { outline: 3px solid var(--coral); }
	.ph img { width: 100%; height: 100%; object-fit: cover; display: block; }
	.ph span { position: absolute; left: 4px; bottom: 4px; font-size: 11px; background: rgba(0, 0, 0, 0.55); color: #fff; padding: 1px 5px; border-radius: 4px; }
	.jump { position: sticky; bottom: 0; display: flex; justify-content: flex-end; gap: 8px; padding-top: 8px; pointer-events: none; }
	.jump button { pointer-events: auto; box-shadow: 0 2px 10px rgba(0, 0, 0, 0.35); }
</style>
