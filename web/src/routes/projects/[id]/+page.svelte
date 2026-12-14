<script lang="ts">
	import { goto } from '$app/navigation';
	import { tick } from 'svelte';
	import { page as route } from '$app/state';
	import { api, errorText, pageFlag, pageName, pageSize, photoSpots, thumbUrl, MONTHS, type Asset, type BackgroundFit, type Crop, type KeyDate, type Layout, type Project, type Slot, type YearEvent } from '#lib/api.ts';
	import Picker from '#lib/Picker.svelte';
	import Cropper from '#lib/Cropper.svelte';
	import DateDialog from '#lib/DateDialog.svelte';

	const id = $derived(route.params.id);
	let project = $state<Project | null>(null);
	let themes = $state<{ key: string; label: string }[]>([]);
	let season = $state<string[]>([]);
	let backgrounds = $state<{ id: string }[]>([]);
	let layouts = $state<Layout[]>([]);
	let sel = $state(1);
	let selSlot = $state(0);
	// Background controls edit the whole calendar or just the selected month.
	let bgScope = $state<'all' | 'page'>('all');
	let error = $state('');
	let rev = $state(0);
	let picking = $state(false);
	// The photo being positioned: not saved until "Save position".
	let cropping = $state<Slot | null>(null);
	let savedAt = $state('');
	let undo = $state<{ text: string; run: () => void } | null>(null);
	let yearError = $state('');
	let settings = $state<HTMLDialogElement>();
	// On a phone, one set of options shows at a time.
	let tab = $state<'pages' | 'photo' | 'dates' | 'style'>('photo');

	$effect(() => {
		api<Project>(`/projects/${id}`)
			.then((p) => {
				project = p;
				sel = p.year === new Date().getFullYear() ? new Date().getMonth() + 1 : 1;
				openAsked();
			})
			.catch((e) => (error = errorText(e)));
		api<{ themes: typeof themes; seasonal: string[]; layouts: Layout[] }>('/themes').then((t) => ((themes = t.themes), (season = t.seasonal), (layouts = t.layouts)));
		loadBackgrounds();
	});

	/** Check and print links here with a page, and a photo to choose. */
	function openAsked() {
		const q = route.url.searchParams;
		const p = Number(q.get('page') ?? NaN);
		if (!project?.pages[p]) return;
		sel = p;
		selSlot = Number(q.get('slot')) || 0;
		picking = q.has('choose');
		goto(`/projects/${id}`, { replace: true, shallow: true });
		tab = 'photo';
	}

	const loadBackgrounds = () => api<{ id: string }[]>('/uploads?kind=background').then((b) => (backgrounds = b));

	async function attempt<T>(f: () => Promise<T>): Promise<T | undefined> {
		error = '';
		try {
			return await f();
		} catch (e) {
			error = errorText(e);
		}
	}
	let saving: Promise<unknown> | null = null;
	async function save(f: () => Promise<Project>): Promise<Project | undefined> {
		undo = null;
		const p = await (saving = attempt(f));
		saving = null;
		if (!p) error = `Not saved. ${error}`;
		else {
			project = p;
			saved();
		}
		return p;
	}
	function saved() {
		rev++;
		savedAt = new Date().toLocaleTimeString('en-GB', { hour: '2-digit', minute: '2-digit' });
	}
	const update = (fields: Partial<Project>) => save(() => api<Project>(`/projects/${id}`, { method: 'PUT', body: fields }));
	const setPage = (body: Record<string, unknown>) => save(() => api<Project>(`/projects/${id}/pages/${sel}`, { method: 'PUT', body }));
	const putSlot = (p: number, s: number, body: Record<string, unknown>) => save(() => api<Project>(`/projects/${id}/pages/${p}/slots/${s}`, { method: 'PUT', body }));

	const cropOf = (s: Slot): Crop => ({ x: s.crop_x, y: s.crop_y, w: s.crop_w, h: s.crop_h });
	const photoOf = (s: Slot) => (s.source ? { source: s.source, asset_id: s.asset_id, upload_id: s.upload_id, asset_w: s.asset_w, asset_h: s.asset_h, crop: cropOf(s) } : {});

	/** Change one photo, then offer to put back what was there. */
	async function changeSlot(body: Record<string, unknown>, done: string) {
		if (!slot) return;
		const [p, s] = [sel, slot.slot];
		// shortcut: undo records whoever pressed it as the photo's chooser; keep the original if two people's private libraries ever need it.
		const before = 'source' in body || !('crop' in body) ? photoOf(slot) : { crop: cropOf(slot) };
		if (await putSlot(p, s, body)) undo = { text: `${pageName(p)} photo ${done}`, run: () => putSlot(p, s, before) };
	}

	async function setTick(e: Event, field: 'show_holidays' | 'show_extras' | 'bleed') {
		const input = e.currentTarget as HTMLInputElement;
		if (!(await update({ [field]: input.checked })) && project) input.checked = project[field];
	}

	async function setYear(e: Event) {
		const input = e.currentTarget as HTMLInputElement;
		const ok = await update({ year: Number(input.value) });
		yearError = ok ? '' : error;
		if (!ok && project) input.value = String(project.year);
	}

	function selectPage(i: number) {
		sel = i;
		selSlot = 0;
		tick().then(() => document.querySelector(".rail [aria-pressed='true']")?.scrollIntoView({ block: 'nearest' }));
	}

	const POSITIONS = [
		['standard', 'Above the grid'],
		['top-left', 'Top left'],
		['top-right', 'Top right'],
		['bottom-left', 'Bottom left'],
		['bottom-right', 'Bottom right'],
		['centre', 'Centre'],
		['label', 'In a box'],
	] as const;
	const STYLES = [
		['serif', 'Classic'],
		['script', 'Handwritten'],
		['caps', 'Capitals'],
	] as const;

	// ---- live preview of the selected page ----
	let previewSrc = $state('');
	let previewWarn = $state('');
	let previewBusy = $state(false);
	let previewSeq = 0;
	$effect(() => {
		const p = sel;
		void rev;
		if (!ready) return;
		const seq = ++previewSeq;
		previewBusy = true;
		fetch(`/api/projects/${id}/preview/${p}`)
			.then(async (r) => {
				if (seq !== previewSeq) return;
				if (!r.ok) throw new Error((await r.json().catch(() => ({}))).error ?? r.statusText);
				const svg = await r.text();
				if (seq !== previewSeq) return;
				URL.revokeObjectURL(previewSrc);
				previewSrc = URL.createObjectURL(new Blob([svg], { type: 'image/svg+xml' }));
				previewWarn = r.headers.get('x-preview-warning') ?? '';
			})
			.catch((e) => (previewWarn = `Preview failed: ${errorText(e)}`))
			.finally(() => seq === previewSeq && (previewBusy = false));
	});

	const page = $derived(project?.pages[sel]);
	const slot = $derived<Slot | undefined>(page?.slots[Math.min(selSlot, (page?.slots.length ?? 1) - 1)]);
	const ready = $derived(!!project);
	const photoUrl = $derived(slot ? thumbUrl(slot) : null);
	const many = $derived((page?.slots.length ?? 1) > 1);
	// First photo on a page, for the page strip.
	const pageThumb = (i: number) => project?.pages[i].slots.map((s) => thumbUrl(s)).find((u) => u) ?? null;
	// Shape of the page's photo area (width / height), from the first slot and its layout.
	const areaAspect = $derived.by(() => {
		const l = layouts.find((x) => x.key === page?.photo_layout);
		const s0 = page?.slots[0];
		if (!l || !s0) return sel === 0 ? 0.71 : 1.41;
		return s0.box_mm[0] / l.rects[0][2] / (s0.box_mm[1] / l.rects[0][3]);
	});

	function pick(a: Asset) {
		picking = false;
		position({ source: 'immich', asset_id: a.id, upload_id: null, asset_w: a.width, asset_h: a.height });
	}

	/** Open the crop window on a new photo, filling the frame from its centre. */
	function position(photo: Partial<Slot>) {
		if (slot) cropping = { ...slot, crop_x: 0, crop_y: 0, crop_w: 1, crop_h: 1, ...photo };
	}

	async function saveCrop(c: Crop) {
		const s = cropping;
		cropping = null;
		if (!s) return;
		const same = s.asset_id === slot?.asset_id && s.upload_id === slot?.upload_id;
		await changeSlot(same ? { crop: c } : { ...photoOf(s), crop: c }, same ? 'moved' : slot?.source ? 'changed' : 'added');
	}

	async function upload(e: Event, kind: 'photo' | 'background') {
		const input = e.currentTarget as HTMLInputElement;
		const file = input.files?.[0];
		input.value = '';
		if (!file) return;
		const fd = new FormData();
		fd.append('file', file);
		const up = await attempt(() => api<{ id: string; width: number; height: number }>(`/uploads?kind=${kind}`, { raw: fd }));
		if (!up) return;
		if (kind === 'photo') {
			position({ source: 'upload', upload_id: up.id, asset_id: null, asset_w: up.width, asset_h: up.height });
		} else {
			await loadBackgrounds();
			await setBackground('custom', up.id);
		}
	}

	// ---- backgrounds, for the whole calendar or one month ----
	const pageScope = $derived(bgScope === 'page');
	const activeTheme = $derived(pageScope ? (page?.theme ?? null) : (project?.theme ?? null));
	const activeDesign = $derived(pageScope && page?.theme ? page.background_upload_id : (project?.background_upload_id ?? null));

	const activeFit = $derived((pageScope ? page?.background_fit : null) ?? project?.background_fit ?? 'cover');
	const FITS: [BackgroundFit, string, string][] = [
		['cover', 'Fill', 'Your design fills the whole page. Edges that don\'t fit are trimmed, and photos may cover part of it.'],
		['stretch', 'Stretch', 'All of your design shows, reshaped to fit the space the photos leave.'],
		['contain', 'Show all', 'All of your design shows in its own shape, with white where it doesn\'t reach.']
	];
	const setFit = (background_fit: BackgroundFit) => (pageScope ? setPage({ background_fit }) : update({ background_fit }));

	function setBackground(theme: string | null, design?: string) {
		const upload = theme === 'custom' ? (design ?? activeDesign ?? backgrounds[0]?.id ?? null) : null;
		if (theme === 'custom' && !upload) return;
		if (pageScope) return setPage({ theme, background_upload_id: upload });
		return update(theme === 'custom' ? { theme, background_upload_id: upload } : { theme: theme ?? 'seasonal' });
	}

	function swatch(key: string): string | null {
		if (key === 'plain' || key === 'custom') return null;
		const k = key === 'seasonal' ? season[(Math.max(sel, 1) - 1) % 12] : key;
		return k ? `/api/themes/${k}.svg?strength=${project?.theme_strength ?? 'soft'}` : null;
	}

	// ---- the photos, where they sit on the preview ----
	let ratio = $state(0.707);
	// Around all the page's photos: x, y, right and bottom as fractions.
	const area = $derived.by(() => {
		const r = page?.slots.map((s) => s.rect) ?? [];
		return { top: Math.min(...r.map((q) => q[1])), bottom: Math.max(...r.map((q) => q[1] + q[3])) };
	});
	// Keep the photo buttons off a heading at the bottom of the photos.
	const actsTop = $derived(!!page && (page.title_pos.startsWith('bottom') || (sel === 0 && page.title_pos === 'standard')));

	function clickPhoto(i: number) {
		if (!many || selSlot === i || !page?.slots[i].source) picking = true;
		selSlot = i;
	}

	// How much of the preview, from the bottom, is the dates part.
	const half = $derived(project?.layout === 'spread' ? 0.495 : 0.5);

	// The everyday layouts, plus the one in use; the rest are behind "More".
	const COMMON = ['single', 'two-across', 'big-left', 'grid-4'];
	let allLayouts = $state(false);
	const shownLayouts = $derived(layouts.filter((l) => allLayouts || COMMON.includes(l.key) || l.key === page?.photo_layout));

	// ---- this month's dates ----
	let dates = $state<KeyDate[]>([]);
	let events = $state<YearEvent[]>([]);
	let dateOpen = $state<{ id: string | null } | null>(null);
	let datesRev = $state(0);
	const wanted = $derived(project ? `/years/${project.year}/events?holidays=${project.show_holidays}&extras=${project.show_extras}` : '');
	$effect(() => {
		void datesRev;
		if (!wanted) return;
		const url = wanted;
		attempt(() => Promise.all([api<YearEvent[]>(url), api<KeyDate[]>('/dates')])).then((r) => {
			if (r && url === wanted) [events, dates] = r;
		});
	});
	const monthDates = $derived(events.filter((e) => e.month === sel));
	const weekday = (e: YearEvent) => new Date(project!.year, e.month - 1, e.day).toLocaleDateString('en-GB', { weekday: 'short' });
	function datesSaved() {
		undo = null;
		datesRev++;
		saved();
	}

	/** Clicking the page opens what belongs to that part of it. */
	let datesHead = $state<HTMLElement>();
	let headingBox = $state<HTMLDetailsElement>();
	async function openPart(part: 'dates' | 'heading') {
		tab = part === 'dates' ? 'dates' : 'style';
		if (part === 'heading' && headingBox) headingBox.open = true;
		await tick();
		const to = part === 'dates' ? datesHead : headingBox?.querySelector('input');
		to?.scrollIntoView({ block: 'nearest' });
		to?.focus();
	}

	// ---- one-line summaries ----
	const themeName = (k: string | null | undefined) => themes.find((t) => t.key === k)?.label ?? '';
	const posName = $derived(POSITIONS.find((p) => p[0] === page?.title_pos)?.[1] ?? '');
	const headingText = $derived(page?.title_text || (sel === 0 ? project?.title || 'Our family' : MONTHS[sel - 1]));

	// ---- on to Check and print, once any change still being typed is saved ----
	const spots = $derived(project ? photoSpots(project) : []);
	const flagged = $derived(new Set(spots.filter((s) => s.empty || s.blurry).map((s) => s.page)).size);
	async function checkAndPrint() {
		if (saving && !(await saving)) return;
		goto(`/projects/${id}/print`);
	}
</script>

<svelte:head><title>{pageName(sel)} · {project?.name ?? 'Calendar'} · Kinfolio</title></svelte:head>

{#snippet layoutIcon(l: Layout)}
	<svg viewBox="0 0 {100 * areaAspect} 100" aria-hidden="true">
		{#each l.rects as [x, y, w, h], ri (ri)}
			<rect x={x * 100 * areaAspect + 2} y={y * 100 + 2} width={w * 100 * areaAspect - 4} height={h * 100 - 4} rx="3" />
		{/each}
	</svg>
{/snippet}

{#snippet photoActions()}
	<button class="primary" onclick={() => (picking = true)}>{photoUrl ? 'Change photo' : 'Choose photo'}</button>
	{#if photoUrl}<button onclick={() => (cropping = slot ?? null)}>Position</button>{/if}
{/snippet}

{#if project && page}
	<main class="editor">
		<div class="bar">
			<a href="/" aria-label="All calendars">← <span class="wide">Calendars</span></a>
			<h1>{project.name}</h1>
			<p class="facts">
				<span class="small wide">{project.paper}{project.layout === 'spread' && project.landscape ? ' landscape' : ''} · {project.layout === 'spread' ? 'two pages' : 'one page'} a month · weeks start {project.week_start === 1 ? 'Monday' : 'Sunday'}{project.bleed ? ' · with bleed' : ''}</span>
				<button class="link" onclick={() => settings?.showModal()} aria-label="Change calendar settings"><span class="wide">Change</span><span class="slim">Settings</span></button>
			</p>
			<div class="state">
				<span role="alert" class="bad">{error}</span>
				<span role="status" class="small">{error || !savedAt ? '' : undo ? undo.text : `Saved ${savedAt}`}{#if undo && !error}<span class="wide">. Saved {savedAt}</span>{/if}</span>
				{#if undo && !error}<button class="link" onclick={undo.run}>Undo</button>{/if}
				<b class:wide={!!undo || !!error}>{13 - flagged} of 13 <span class="wide">pages</span> ready</b>
			</div>
			<button class="primary print" onclick={checkAndPrint}>Check and print</button>
		</div>

		<nav class="rail" class:off={tab !== 'pages'} aria-label="Pages">
			{#each project.pages as _, i (i)}
				{@const u = pageThumb(i)}
				{@const flag = pageFlag(spots, i)}
				<button aria-pressed={sel === i} onclick={() => selectPage(i)} aria-label="{pageName(i)}{flag ? `, ${flag.toLowerCase()}` : ''}">
					<span class="pic" class:none={!u}>{#if u}<img src={u} alt="" loading="lazy" />{/if}{#if flag}<b class="tag" class:bad={flag === 'Empty'}>{flag}</b>{/if}</span>
					<span class="name">{pageName(i)}</span>
				</button>
			{/each}
		</nav>

		<section class="stage" aria-label="The page">
			<div class="scroll">
				<div class="sheet" class:busy={previewBusy} class:tall={project.layout === 'spread' && !project.landscape && sel > 0} style:--r={ratio}>
					{#if previewSrc}<img src={previewSrc} alt="Preview of {sel === 0 ? 'the cover' : MONTHS[sel - 1]}" onload={(e) => { const i = e.currentTarget as HTMLImageElement; if (i.naturalHeight) ratio = i.naturalWidth / i.naturalHeight; }} />{/if}
					{#each page.slots as s, i (i)}
						<button class="spot" class:many tabindex={many ? 0 : -1} aria-pressed={many ? selSlot === i : undefined} aria-label={many ? `Photo ${i + 1}${s.source ? '' : ', empty'}` : `${photoUrl ? 'Change' : 'Choose'} the photo`} style:left="{s.rect[0] * 100}%" style:top="{s.rect[1] * 100}%" style:width="{s.rect[2] * 100}%" style:height="{s.rect[3] * 100}%" onclick={() => clickPhoto(i)}></button>
					{/each}
					{#if sel > 0}
						<button class="spot" tabindex="-1" aria-label="Change the heading" style:left="0" style:right="0" style:top="{(1 - half) * 100}%" style:height="{half * 17}%" onclick={() => openPart('heading')}></button>
						<button class="spot" tabindex="-1" aria-label="Change the dates" style:left="0" style:right="0" style:top="{(1 - half * 0.83) * 100}%" style:bottom="0" onclick={() => openPart('dates')}></button>
					{/if}
					<div class="acts" class:top={actsTop} style:top="{(actsTop ? area.top : area.bottom) * 100}%">{@render photoActions()}</div>
				</div>
			</div>
			<button class="turn prev" onclick={() => selectPage((sel + 12) % 13)} aria-label="Previous page: {pageName((sel + 12) % 13)}">‹</button>
			<button class="turn next" onclick={() => selectPage((sel + 1) % 13)} aria-label="Next page: {pageName((sel + 1) % 13)}">›</button>
			{#if previewWarn}<p class="err warn">{previewWarn}</p>{/if}
		</section>

		<section class="panel" class:off={tab === 'pages'} aria-label="{pageName(sel)} options">
			<div class="part" class:off={tab !== 'photo'}>
				<h2>{pageName(sel)}</h2>
				<p class="small">
					{many ? `Photo ${selSlot + 1} of ${page.slots.length}: ` : ''}{slot?.source ? `${many ? 'chosen' : 'Photo chosen'} by ${slot.picked_by_name ?? 'someone'}${slot.source === 'upload' ? ' (uploaded)' : ''}` : many ? 'empty' : 'No photo yet'}
				</p>
				{#if slot?.blurry}<p class="err">This may print blurry. Zoom out in Position, or choose a larger photo.</p>{/if}
				<div class="actions narrow-only">{@render photoActions()}</div>
				<div class="more">
					<label class="file link">Upload a photo<input type="file" accept="image/jpeg,image/png,image/webp" onchange={(e) => upload(e, 'photo')} /></label>
					{#if photoUrl}<button class="link" onclick={() => changeSlot({}, 'removed')}>Remove photo</button>{/if}
				</div>
				<h3>Layout</h3>
				<div class="layouts" role="group" aria-label="Photo layout">
					{#each shownLayouts as l (l.key)}
						<button aria-pressed={page.photo_layout === l.key} title={l.label} aria-label={l.label} onclick={() => ((selSlot = 0), setPage({ photo_layout: l.key }))}>{@render layoutIcon(l)}</button>
					{/each}
					<button class="all" aria-expanded={allLayouts} onclick={() => (allLayouts = !allLayouts)}>{allLayouts ? 'Fewer' : 'More'}</button>
				</div>
			</div>

			<div class="part" class:off={tab !== 'dates'} class:narrow-only={sel === 0}>
				{#if sel === 0}
					<p class="small">The cover has no dates. Choose a month to see its dates.</p>
				{:else}
					<div class="dhead">
						<h3 bind:this={datesHead} tabindex="-1">Dates in {pageName(sel)}</h3>
						<button class="link" onclick={() => (dateOpen = { id: null })}>Add a date</button>
					</div>
					<ul class="dates">
						{#each monthDates as e, n (n)}
							<li class:plain={!e.id}>
								<b>{e.day} {weekday(e)}</b><span>{e.label}</span>
								{#if e.id}<button class="link" onclick={() => (dateOpen = { id: e.id })} aria-label="Edit {e.label}">Edit</button>{/if}
							</li>
						{:else}
							<li class="plain"><span>Nothing this month.</span></li>
						{/each}
					</ul>
				{/if}
			</div>

			<div class="part" class:off={tab !== 'style'}>
				<details class="opt" bind:this={headingBox}>
					<summary><span><b>Heading{sel > 0 ? ' and note' : ''}</b><span class="small">“{headingText}”, {posName === 'Above the grid' ? (sel === 0 ? 'at the bottom, with the year' : 'above the dates') : posName === 'In a box' ? 'in a box on the photo' : `${posName.toLowerCase()} of the photo`}</span></span><span class="ch"></span></summary>
					<label>
						Heading
						<input value={page.title_text ?? ''} maxlength="40" placeholder={sel === 0 ? project.title || 'Our family' : MONTHS[sel - 1]} onchange={(e) => setPage({ title_text: e.currentTarget.value })} />
					</label>
					<p class="small">Leave empty to show {sel === 0 ? 'the family name' : `“${MONTHS[sel - 1]}”`}.</p>
					<p class="lab">Where it goes</p>
					<div class="chips" role="group" aria-label="Where the heading goes">
						{#each POSITIONS as [k, label] (k)}
							<button aria-pressed={page.title_pos === k} onclick={() => setPage({ title_pos: k })}>{k === 'standard' ? (sel === 0 ? 'Bottom, with the year' : 'Above the dates') : label}</button>
						{/each}
					</div>
					<p class="lab">Lettering</p>
					<div class="seg" role="group" aria-label="Lettering">
						{#each STYLES as [k, label] (k)}
							<button aria-pressed={page.title_style === k} onclick={() => setPage({ title_style: k })}>{label}</button>
						{/each}
					</div>
					{#if page.title_pos !== 'standard' || sel === 0}
						<p class="lab">Colour</p>
						<div class="seg" role="group" aria-label="Heading colour">
							<button aria-pressed={page.title_ink === 'light'} onclick={() => setPage({ title_ink: 'light' })}>Light</button>
							<button aria-pressed={page.title_ink === 'dark'} onclick={() => setPage({ title_ink: 'dark' })}>Dark</button>
						</div>
					{/if}
					{#if sel > 0}
						<label>
							Note beside the month (optional)
							<input value={page.note ?? ''} maxlength="60" placeholder="Holiday in Cornwall" onchange={(e) => setPage({ note: e.currentTarget.value })} />
						</label>
						<p class="small">Shows instead of the family name and year.</p>
					{/if}
				</details>

				<details class="opt">
					<summary><span><b>Background</b><span class="small">{page.theme ? `${themeName(page.theme)}, ${sel === 0 ? 'just the cover' : `just ${MONTHS[sel - 1]}`}` : `${themeName(project.theme)}, same as the whole calendar`}</span></span><span class="ch"></span></summary>
					<div class="seg" role="group" aria-label="Change the background for">
						<button aria-pressed={!pageScope} onclick={() => (bgScope = 'all')}>Whole calendar</button>
						<button aria-pressed={pageScope} onclick={() => (bgScope = 'page')}>{sel === 0 ? 'Just the cover' : `Just ${MONTHS[sel - 1]}`}</button>
					</div>
					{#if sel === 0 && !page.framed}
						<p class="small">The cover's background only shows when its photos are framed.</p>
					{/if}
					{#if !pageScope}
						<div class="seg" role="group" aria-label="Strength">
							<button aria-pressed={project.theme_strength === 'soft'} onclick={() => update({ theme_strength: 'soft' })}>Soft</button>
							<button aria-pressed={project.theme_strength === 'bold'} onclick={() => update({ theme_strength: 'bold' })}>Bold</button>
						</div>
					{/if}
					<div class="bgs">
						{#if pageScope}
							<button aria-pressed={page.theme === null} onclick={() => setBackground(null)}>
								{#if swatch(project.theme)}<img src={swatch(project.theme)} alt="" />{:else if project.theme === 'custom' && project.background_upload_id}<img src="/api/uploads/{project.background_upload_id}/image" alt="" />{:else}<span class="blank"></span>{/if}
								<span>Same as calendar</span>
							</button>
						{/if}
						{#each themes as t (t.key)}
							{@const s = swatch(t.key)}
							<button aria-pressed={activeTheme === t.key} onclick={() => setBackground(t.key)} disabled={t.key === 'custom' && !backgrounds.length}>
								{#if s}<img src={s} alt="" />{:else if t.key === 'custom' && (activeDesign ?? backgrounds[0])}<img src="/api/uploads/{activeDesign ?? backgrounds[0].id}/image" alt="" />{:else}<span class="blank"></span>{/if}
								<span>{t.label}</span>
							</button>
						{/each}
					</div>
					{#if backgrounds.length > 1 && activeTheme === 'custom'}
						<div class="bgs">
							{#each backgrounds as b (b.id)}
								<button aria-pressed={activeDesign === b.id} onclick={() => setBackground('custom', b.id)} aria-label="Use this design">
									<img src="/api/uploads/{b.id}/image" alt="" />
								</button>
							{/each}
						</div>
					{/if}
					{#if activeTheme === 'custom'}
						<p class="small" id="fit">How your design fits</p>
						<div class="seg" role="group" aria-labelledby="fit">
							{#each FITS as [key, label] (key)}
								<button aria-pressed={activeFit === key} onclick={() => setFit(key)}>{label}</button>
							{/each}
						</div>
						<p class="small hint">{FITS.find(([key]) => key === activeFit)?.[2]}</p>
					{/if}
					<div class="actions">
						<label class="button file">Upload my own design<input type="file" accept="image/jpeg,image/png,image/webp" onchange={(e) => upload(e, 'background')} /></label>
					</div>
				</details>

				<details class="opt">
					<summary><span><b>Photo edges</b><span class="small">{page.framed ? 'Framed' : 'To the edge'}</span></span><span class="ch"></span></summary>
					<div class="seg" role="group" aria-label="Photo edges">
						<button aria-pressed={!page.framed} onclick={() => setPage({ framed: false })}>To the edge</button>
						<button aria-pressed={page.framed} onclick={() => setPage({ framed: true })}>Framed</button>
					</div>
				</details>
			</div>
		</section>

		<div class="tabs" role="group" aria-label="Show options for">
			{#each [['pages', 'Pages'], ['photo', 'Photo'], ['dates', 'Dates'], ['style', 'Style']] as const as [k, label] (k)}
				<button aria-pressed={tab === k} onclick={() => (tab = k)}>{label}</button>
			{/each}
		</div>
	</main>

	<dialog bind:this={settings} class="settings" aria-labelledby="settings-title">
		<div class="dialog-head">
			<h3 id="settings-title">Calendar settings</h3>
			<button onclick={() => settings?.close()}>Done</button>
		</div>
		<label>Name in your list <input value={project.name} onchange={(e) => update({ name: e.currentTarget.value })} maxlength="80" /></label>
		<label>Family name on the pages <input value={project.title} maxlength="40" placeholder="The Smiths" onchange={(e) => update({ title: e.currentTarget.value })} /></label>
		<div class="grid3">
			<label>Year <input type="number" value={project.year} min="1900" max="2199" onchange={setYear} aria-invalid={!!yearError} aria-describedby="year-error" /></label>
			<div>
				<p class="lab">Paper</p>
				<div class="seg" role="group" aria-label="Paper">
					{#each ['A5', 'A4', 'A3'] as const as p (p)}
						<button aria-pressed={project.paper === p} onclick={() => update({ paper: p })}>{p}</button>
					{/each}
				</div>
			</div>
			<div>
				<p class="lab">Weeks start on</p>
				<div class="seg" role="group" aria-label="Weeks start on">
					<button aria-pressed={project.week_start === 1} onclick={() => update({ week_start: 1 })}>Mon</button>
					<button aria-pressed={project.week_start === 0} onclick={() => update({ week_start: 0 })}>Sun</button>
				</div>
			</div>
		</div>
		<p class="err" id="year-error" hidden={!yearError}>{yearError}</p>
		<p class="lab">Pages</p>
		<div class="seg" role="group" aria-label="Pages">
			<button aria-pressed={project.layout !== 'spread'} onclick={() => update({ layout: 'photo-top' })}>One page a month</button>
			<button aria-pressed={project.layout === 'spread'} onclick={() => update({ layout: 'spread' })}>Two pages a month</button>
		</div>
		<p class="small">{project.layout === 'spread'
			? 'Photos on one page, dates on the next, with the binding between. Opens to twice the paper height. Print double-sided.'
			: 'Photos and dates share each page. Print single-sided.'}</p>
		{#if project.layout === 'spread'}
			<div class="seg" role="group" aria-label="Which way up">
				<button aria-pressed={!project.landscape} onclick={() => update({ landscape: false })}>Portrait</button>
				<button aria-pressed={project.landscape} onclick={() => update({ landscape: true })}>Landscape</button>
			</div>
		{/if}
		<label class="check"><input type="checkbox" checked={project.show_holidays} onchange={(e) => setTick(e, 'show_holidays')} />Bank holidays</label>
		<label class="check"><input type="checkbox" checked={project.show_extras} onchange={(e) => setTick(e, 'show_extras')} />Other days (Mother's Day, clocks change, Halloween…)</label>
		<label class="check"><input type="checkbox" checked={project.bleed} onchange={(e) => setTick(e, 'bleed')} />Add 3 mm bleed for the printer</label>
		<p class="small hint">Only tick this if your printer's guide asks for pages with bleed ({pageSize(project, true)}). If it wants plain {project.paper} pages, leave it off: Doxzoo, for example, takes plain {project.paper} and prints to the edge itself.</p>
		{#if error && !yearError}<p class="err">{error}</p>{/if}
	</dialog>

	{#if picking}
		<Picker year={project.year} page={sel} slot={many ? selSlot : null} onpick={pick} onclose={() => (picking = false)} />
	{/if}
	{#if cropping}
		<Cropper row={cropping} onsave={saveCrop} onclose={() => (cropping = null)} />
	{/if}
	{#if dateOpen}
		<DateDialog date={dates.find((d) => d.id === dateOpen?.id) ?? null} month={sel || 1} year={project.year} onsaved={datesSaved} onclose={() => (dateOpen = null)} />
	{/if}
{:else if error}
	<main class="wrap"><p class="err">{error}</p></main>
{/if}

<style>
	.editor { display: grid; grid-template: 'bar bar bar' auto 'rail stage panel' minmax(0, 1fr) / 236px minmax(0, 1fr) 350px; height: calc(100dvh - 65px); min-height: 480px; }
	.bar { grid-area: bar; display: flex; align-items: center; gap: 6px 18px; padding: 12px 28px; border-bottom: 1px solid var(--line); }
	.bar > a { flex: none; font-weight: 600; text-decoration: none; white-space: nowrap; }
	.bar > a:hover { text-decoration: underline; }
	.bar h1 { font-size: 28px; color: light-dark(var(--plum), #e7d4f2); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; padding-bottom: 3px; }
	.facts { display: flex; align-items: center; gap: 6px; margin: 0; flex: none; }
	.state { margin-left: auto; display: flex; align-items: center; gap: 14px; font-size: 15px; text-align: right; }
	.state .bad { color: var(--bad); font-weight: 600; }
	.state b, .print { flex: none; }

	.rail { grid-area: rail; overflow-y: auto; display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); grid-auto-rows: max-content; gap: 14px 12px; padding: 18px 16px 18px 28px; border-right: 1px solid var(--line); }
	.rail button { display: block; min-height: 0; padding: 0; border: 0; border-radius: 8px; background: none; text-align: left; }
	.pic { display: block; position: relative; aspect-ratio: 5 / 4; border-radius: 7px; overflow: hidden; border: 1px solid var(--line); }
	.pic.none { background: light-dark(#efe8f3, #2a2131); }
	.pic img { display: block; width: 100%; height: 100%; object-fit: cover; }
	.name { display: block; margin-top: 4px; font-size: 14px; line-height: 1.5; }
	.pic .tag { position: absolute; right: 4px; bottom: 4px; font-size: 12px; line-height: 1.3; }
	.rail button:hover .pic { border-color: var(--mute); }
	.rail button[aria-pressed='true'] .pic { outline: 3px solid var(--coral); outline-offset: 1px; }
	.rail button[aria-pressed='true'] .name { color: var(--bad); }

	.stage { grid-area: stage; position: relative; background: light-dark(#ece6f0, #0f0b12); min-height: 0; }
	.scroll { container-type: size; height: 100%; overflow: auto; display: grid; padding: 20px; }
	.sheet { --fit: min(100cqw - 116px, 100cqh * var(--r)); position: relative; margin: auto; width: var(--fit); aspect-ratio: var(--r); background: #fff; box-shadow: 0 10px 30px rgba(30, 10, 40, 0.25); }
	/* Two upright pages are too tall to fit and still read: scroll instead. */
	.sheet.tall { width: max(var(--fit), min(380px, 100cqw - 116px)); }
	.sheet > img { display: block; width: 100%; height: 100%; transition: opacity 0.2s; }
	.sheet.busy > img { opacity: 0.6; }
	.spot { position: absolute; min-height: 0; padding: 0; border: 0; border-radius: 0; background: none; }
	.spot::after { content: ''; position: absolute; inset: 7px; border: 3px solid #fff; box-shadow: 0 0 0 1px rgba(30, 10, 40, 0.45), inset 0 0 0 1px rgba(30, 10, 40, 0.45); opacity: 0; }
	.spot:hover::after, .spot.many[aria-pressed='true']::after { opacity: 1; }
	.spot:focus-visible { outline-offset: -3px; z-index: 1; }
	.acts { position: absolute; left: 50%; transform: translate(-50%, calc(-100% - 20px)); display: flex; gap: 10px; z-index: 2; }
	.acts.top { transform: translate(-50%, 20px); }
	.acts button, .narrow-only button { white-space: nowrap; }
	.acts button { box-shadow: 0 2px 10px rgba(20, 8, 28, 0.35); }
	.turn { position: absolute; top: 50%; width: 46px; height: 46px; margin-top: -23px; padding: 0 0 3px; border-radius: 50%; font-size: 24px; }
	.prev { left: 12px; }
	.next { right: 12px; }
	.warn { position: absolute; left: 12px; right: 12px; bottom: 8px; margin: 0; padding: 8px 12px; background: var(--bg); border-radius: 8px; }

	.panel { grid-area: panel; overflow-y: auto; padding: 20px 28px 28px 22px; border-left: 1px solid var(--line); }
	.panel h2 { margin: 0; }
	.panel h3 { font: 600 16px Figtree, sans-serif; color: var(--ink); margin: 14px 0 6px; }
	.panel p { margin: 4px 0; }
	.more { display: flex; gap: 14px; }
	.more .link { display: inline-flex; align-items: center; font: 600 15px Figtree, sans-serif; color: light-dark(var(--plum), #e7d4f2); }
	.more .link:first-child { margin-left: -4px; }
	.layouts { display: flex; flex-wrap: wrap; gap: 6px; padding-bottom: 14px; }
	.layouts button { padding: 4px; min-height: 44px; width: 50px; }
	.layouts .all { width: auto; padding: 0 12px; }
	.layouts svg { display: block; width: 100%; max-height: 48px; fill: light-dark(#d0c0db, #5a4968); }
	.layouts button[aria-pressed='true'] { border-color: var(--coral); outline: 2px solid var(--coral); }
	.layouts button[aria-pressed='true'] svg { fill: var(--coral); }
	.dhead { display: flex; justify-content: space-between; align-items: center; margin-top: 12px; }
	.dhead h3 { margin: 0; }
	.dates { list-style: none; margin: 0 0 18px; padding: 0; }
	.dates li { display: grid; grid-template-columns: 62px minmax(0, 1fr) auto; gap: 8px; align-items: center; min-height: 44px; border-bottom: 1px solid var(--line); overflow-wrap: anywhere; }
	.dates b { font-variant-numeric: tabular-nums; }
	.dates li.plain { color: var(--mute); font-size: 15px; }
	.dates li.plain span:only-child { grid-column: 1 / -1; }

	.opt { border-top: 1px solid var(--line); }
	.opt[open] { padding-bottom: 18px; }
	.opt summary { display: flex; justify-content: space-between; align-items: center; gap: 12px; padding: 12px 0; cursor: pointer; list-style: none; }
	.opt summary::-webkit-details-marker { display: none; }
	.opt summary .small { display: block; }
	.opt summary:focus-visible { outline: 3px solid var(--coral); outline-offset: 2px; }
	.ch { flex: none; font-weight: 600; color: light-dark(var(--plum), #e7d4f2); }
	.ch::after { content: 'Change'; }
	.opt[open] .ch::after { content: 'Close'; }
	.lab { font-size: 14px; font-weight: 600; color: var(--mute); margin: 12px 0 4px; }
	.chips { display: flex; flex-wrap: wrap; gap: 6px; }
	.chips button { min-height: 36px; padding: 0 10px; font-size: 14px; }
	.chips button[aria-pressed='true'] { background: var(--plum); border-color: var(--plum); color: #fff; }
	.opt .seg + .seg { margin-top: 8px; }
	.bgs { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 8px; margin-top: 8px; }
	.bgs button { padding: 0; min-height: 0; border-radius: 10px; overflow: hidden; display: flex; flex-direction: column; align-items: stretch; font-size: 13px; }
	.bgs img, .bgs .blank { display: block; width: 100%; aspect-ratio: 4/3; object-fit: cover; background: #fff; }
	.bgs span:not(.blank) { padding: 4px 6px; text-align: left; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
	.bgs button[aria-pressed='true'] { outline: 3px solid var(--coral); outline-offset: 1px; border-color: var(--coral); }

	.settings { width: min(620px, 96vw); }
	.settings .small { margin: 4px 0 0; }
	.settings .lab { margin-bottom: 0; }
	.settings .hint { margin-left: 28px; }

	.tabs, .slim, .narrow-only { display: none; }

	@media (max-width: 1180px) {
		.editor { grid-template-columns: 124px minmax(0, 1fr) 310px; }
		.rail { grid-template-columns: minmax(0, 1fr); padding: 14px 12px; }
		.bar { padding: 10px 16px; flex-wrap: wrap; }
		.facts .small { display: none; }
	}
	/* A phone or small tablet: the page on top, one set of options under it. */
	@media (max-width: 900px) {
		.editor { grid-template: 'bar' auto 'stage' minmax(0, 1.25fr) 'opts' minmax(0, 1fr) 'tabs' auto / minmax(0, 1fr); height: 100dvh; min-height: 440px; }
		.wide, .facts .wide { display: none; }
		.slim { display: inline; }
		.bar { gap: 2px 10px; padding: 6px 12px; }
		.bar h1 { font-size: 20px; flex: 1 1 40%; }
		.bar > a { padding: 8px 4px; font-size: 20px; }
		.facts { order: 4; }
		.facts .link { min-height: 32px; font-size: 14px; }
		.state { order: 5; flex: 1 1 auto; margin: 0; gap: 10px; font-size: 14px; text-align: left; min-height: 24px; }
		.state b { margin-left: auto; }
		.state .link { min-height: 28px; }
		.print { min-height: 40px; padding: 0 12px; font-size: 15px; }
		.off { display: none; }
		.rail, .panel { grid-area: opts; border: 0; padding: 12px 16px; }
		.rail { grid-template-columns: repeat(auto-fill, minmax(84px, 1fr)); }
		.scroll { padding: 12px; }
		.acts { display: none; }
		.actions.narrow-only { display: flex; margin-top: 8px; }
		.part.narrow-only:not(.off) { display: block; }
		.tabs { grid-area: tabs; display: grid; grid-template-columns: repeat(4, 1fr); gap: 6px; padding: 6px 10px calc(6px + env(safe-area-inset-bottom)); border-top: 1px solid var(--line); }
		.tabs button { border-color: transparent; background: none; padding: 0; }
		.tabs button[aria-pressed='true'] { background: var(--plum); color: #fff; }
		.dhead, .panel h3 { margin-top: 0; }
	}
</style>
