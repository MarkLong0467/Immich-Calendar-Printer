<script lang="ts">
	import { api, errorText, KINDS, MONTHS, type KeyDate, type Kind } from './api.ts';

	/** Add a key date, or change one. `month` and `year` start off a new date and the one-year change. */
	let { date, month = 1, year = new Date().getFullYear() + 1, onsaved, onclose }: { date: KeyDate | null; month?: number; year?: number; onsaved: () => unknown; onclose: () => void } = $props();

	let dlg: HTMLDialogElement;
	$effect(() => {
		dlg.showModal();
	});

	// svelte-ignore state_referenced_locally
	let form = $state({
		name: date?.name ?? '',
		kind: date?.kind ?? ('birthday' as Kind),
		day: date?.day ?? 1,
		month: date?.month ?? month,
		start_year: date?.start_year?.toString() ?? '',
		colour: date?.colour ?? '#e4572e',
		useColour: !!date?.colour,
		show: date?.show ?? true
	});
	let error = $state('');

	// One-year change ("Grandma's 80th party" or skip it this year)
	// svelte-ignore state_referenced_locally
	let ovYear = $state(year);
	let ovLabel = $state('');
	let ovHidden = $state(false);

	async function save(e: SubmitEvent) {
		e.preventDefault();
		error = '';
		const body = {
			name: form.name,
			kind: form.kind,
			day: Number(form.day),
			month: Number(form.month),
			start_year: form.start_year.trim() ? Number(form.start_year) : null,
			colour: form.useColour ? form.colour : null,
			show: form.show
		};
		try {
			if (date) await api(`/dates/${date.id}`, { method: 'PUT', body });
			else await api('/dates', { body });
			onsaved();
			dlg.close();
		} catch (err) {
			error = errorText(err);
		}
	}

	async function setOverride(y: number, label: string | null, hidden: boolean) {
		if (!date) return;
		error = '';
		try {
			await api(`/dates/${date.id}/overrides/${y}`, { method: 'PUT', body: { label, hidden } });
			ovLabel = '';
			ovHidden = false;
			onsaved();
		} catch (err) {
			error = errorText(err);
		}
	}

	const needsYear = $derived(form.kind === 'once');
	const yearHint = $derived(
		form.kind === 'birthday' ? 'Year born, to show ages (optional)' : form.kind === 'anniversary' ? 'Year it started, to count years (optional)' : 'Year'
	);
</script>

<dialog bind:this={dlg} {onclose} aria-labelledby="date-title">
	<form onsubmit={save}>
		<h3 id="date-title">{date ? 'Edit date' : 'Add a date'}</h3>
		<label>Name <input bind:value={form.name} required maxlength="60" placeholder="Grandma Jean" /></label>
		<label>
			Type
			<select bind:value={form.kind}>
				{#each KINDS as [k, l] (k)}<option value={k}>{l}</option>{/each}
			</select>
		</label>
		<div class="grid3">
			<label>Day <input type="number" bind:value={form.day} min="1" max="31" required /></label>
			<label>
				Month
				<select bind:value={form.month}>
					{#each MONTHS as m, i (m)}<option value={i + 1}>{m}</option>{/each}
				</select>
			</label>
			{#if form.kind !== 'event'}
				<label>Year <input bind:value={form.start_year} inputmode="numeric" pattern="[0-9]{'{4}'}" required={needsYear} /></label>
			{/if}
		</div>
		{#if form.kind !== 'event'}<p class="small">{yearHint}</p>{/if}
		<label class="check"><input type="checkbox" bind:checked={form.useColour} />Use a colour</label>
		{#if form.useColour}<input type="color" bind:value={form.colour} aria-label="Colour" />{/if}
		<label class="check"><input type="checkbox" bind:checked={form.show} />Show on calendars</label>
		<div class="actions">
			<button class="primary">Save</button>
			<button type="button" onclick={() => dlg.close()}>Cancel</button>
		</div>
		{#if error}<p class="err" role="alert">{error}</p>{/if}
	</form>

	{#if date}
		<div class="card ov">
			<h3>Just for one year</h3>
			<p class="small">Change the wording for one year, or leave the date off that year's calendar.</p>
			{#each date.overrides as o (o.year)}
				<div class="ovrow">
					<span><b>{o.year}</b>: {o.hidden ? 'left off' : `"${o.label}"`}</span>
					<button class="quiet" onclick={() => setOverride(o.year, null, false)}>Remove</button>
				</div>
			{/each}
			<div class="grid2">
				<label>Year <input type="number" bind:value={ovYear} min="1900" max="2199" /></label>
				<label>Wording <input bind:value={ovLabel} maxlength="60" placeholder="Jean's 80th party" disabled={ovHidden} /></label>
			</div>
			<label class="check"><input type="checkbox" bind:checked={ovHidden} />Leave it off {ovYear}'s calendar</label>
			<div class="actions">
				<button onclick={() => setOverride(ovYear, ovHidden ? null : ovLabel, ovHidden)} disabled={!ovHidden && !ovLabel.trim()}>Save for {ovYear}</button>
			</div>
		</div>
	{/if}
</dialog>

<style>
	dialog { width: min(560px, 96vw); }
	form h3, .ov h3 { margin-top: 0; }
	.ov { margin-top: 18px; }
	.ovrow { display: flex; justify-content: space-between; align-items: center; border-bottom: 1px solid var(--line); }
	@media (max-width: 600px) { dialog { width: 100vw; max-width: none; height: 100dvh; max-height: none; margin: 0; border: 0; border-radius: 0; } }
</style>
