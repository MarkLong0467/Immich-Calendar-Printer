<script lang="ts">
	import { page as route } from '$app/state';
	import { api, errorText, pageFlag, pageName, pageSize, photoSpots, MONTHS, type Project, type Render, type YearEvent } from '#lib/api.ts';

	const id = $derived(route.params.id);
	let project = $state<Project | null>(null);
	let events = $state<YearEvent[]>([]);
	let error = $state('');

	// ---- pictures of every page, one at a time to go easy on the server ----
	let pics = $state<{ src?: string; warn?: string }[]>([]);
	// Stops the pictures and the PDF progress when you leave.
	let stop = new AbortController();

	$effect(() => {
		const pid = id;
		const here = (stop = new AbortController());
		const urls: string[] = [];
		project = null;
		pics = [];
		error = '';
		(async () => {
			const p = await api<Project>(`/projects/${pid}`);
			if (here.signal.aborted) return;
			project = p;
			if (p.renders[0] && busy(p.renders[0])) follow(p.renders[0]);
			else if (p.renders[0]?.status === 'failed') job = p.renders[0];
			events = await api<YearEvent[]>(`/years/${p.year}/events?holidays=${p.show_holidays}&extras=${p.show_extras}`);
			for (let i = 0; i < 13 && !here.signal.aborted; i++) {
				try {
					const r = await fetch(`/api/projects/${pid}/preview/${i}`, { signal: here.signal });
					if (!r.ok) throw new Error();
					const src = URL.createObjectURL(await r.blob());
					urls.push(src);
					pics[i] = { src, warn: r.headers.get('x-preview-warning') ? "Immich couldn't supply a photo just now. Try again before you make the PDF." : undefined };
				} catch {
					pics[i] = { warn: "This page's picture couldn't be made. Reload to try again." };
				}
			}
		})().catch((e) => {
			if (!here.signal.aborted) error = errorText(e);
		});
		return () => {
			here.abort();
			urls.forEach((u) => URL.revokeObjectURL(u));
		};
	});

	// ---- what needs a look ----
	const spots = $derived(project ? photoSpots(project) : []);
	const empty = $derived(spots.filter((s) => s.empty));
	const blurry = $derived(spots.filter((s) => s.blurry));
	const failed = $derived(pics.map((p, page) => ({ page, warn: p?.warn })).filter((p) => p.warn));
	const look = $derived(new Set([...empty, ...blurry, ...failed].map((s) => s.page)).size);
	const tag = (i: number) => pageFlag(spots, i);
	const fix = (s: { page: number; slot: number }) => `/projects/${id}?page=${s.page}&slot=${s.slot}&choose`;

	// ---- dates to read through ----
	const family = $derived(events.filter((e) => e.kind !== 'holiday' && e.kind !== 'extra').length);
	const holidays = $derived(events.filter((e) => e.kind === 'holiday').length);
	const others = $derived(events.length - family - holidays);
	const months = $derived(MONTHS.map((name, i) => ({ name, items: events.filter((e) => e.month === i + 1) })).filter((m) => m.items.length));
	const count = (n: number, one: string, many: string) => `${n} ${n === 1 ? one : many}`;
	const weekday = (e: YearEvent) => new Date(project!.year, e.month - 1, e.day).toLocaleDateString('en-GB', { weekday: 'short' });

	// ---- the PDF ----
	const busy = (r: Render) => r.status === 'queued' || r.status === 'running';
	let job = $state<Render | null>(null);
	const making = $derived(!!job && busy(job));
	const pdfs = $derived(project?.renders.filter((r) => r.status === 'done') ?? []);
	const current = $derived(pdfs[0] && !pdfs[0].stale ? pdfs[0] : null);

	async function makePdf() {
		if (making) return;
		error = '';
		try {
			const r = await api<{ id: string }>(`/projects/${id}/render`, { method: 'POST' });
			await follow({ id: r.id, status: 'queued', progress: 0, message: 'Waiting to start', bytes: null, created_at: '', error: null });
		} catch (e) {
			error = errorText(e);
		}
	}

	/** Watch a PDF being made, including one started before this page was opened. */
	async function follow(r: Render) {
		const pid = id;
		const { signal } = stop;
		job = r;
		try {
			while (job && busy(job)) {
				await new Promise((res) => setTimeout(res, 1000));
				if (signal.aborted) return;
				job = await api<Render>(`/renders/${r.id}`);
			}
			const p = await api<Project>(`/projects/${pid}`);
			if (!signal.aborted) project = p;
		} catch (e) {
			if (signal.aborted) return;
			job = null;
			error = errorText(e);
		}
	}

	const mb = (b: number | null) => (b ? `${(b / 1048576).toFixed(1)} MB` : '');
	const when = (s: string) => new Date(s).toLocaleString('en-GB', { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' });
	const turned = $derived(project?.layout === 'spread' && project.landscape);
</script>

<svelte:head><title>Check and print · {project?.name ?? 'Calendar'} · Kinfolio</title></svelte:head>

<main class="wrap">
	<div class="head">
		<a href="/projects/{id}">← Back to editing</a>
		<h1>Check and print</h1>
		{#if project}<span class="small">{project.name}</span>{/if}
	</div>

	{#if project}
		<div class="cols">
			<ol class="sheet" class:wide={turned}>
				{#each project.pages as _, i (i)}
					<li>
						<a href="/projects/{id}?page={i}" class:flag={!!tag(i) || !!pics[i]?.warn} aria-label="{pageName(i)}{tag(i) ? `, ${tag(i).toLowerCase()}` : ''}: edit this page">
							<span class="pic">{#if pics[i]?.src}<img src={pics[i].src} alt="" />{/if}</span>
							<span class="name">{pageName(i)} {#if tag(i)}<b class="tag" class:bad={tag(i) === 'Empty'}>{tag(i)}</b>{/if}</span>
						</a>
					</li>
				{/each}
			</ol>

			<div class="side">
				<h2>{look ? `${count(look, 'page needs', 'pages need')} a look` : 'Every page has its photos'}</h2>
				{#if empty.length > 3}
					<div class="row">
						<p><b>{empty.length} photos still to choose</b><span class="small">Each would print as an empty block.</span></p>
						<a class="button" href={fix(empty[0])}>Choose photos</a>
					</div>
				{:else}
					{#each empty as s (`${s.page}-${s.slot}`)}
						<div class="row">
							<p><b>{s.name}: no photo</b><span class="small">It would print as an empty block.</span></p>
							<a class="button" href={fix(s)} aria-label="Choose photo for {s.name}">Choose photo</a>
						</div>
					{/each}
				{/if}
				{#each blurry as s (`${s.page}-${s.slot}`)}
					<div class="row">
						<p><b>{s.name}: may print blurry</b><span class="small">The photo is too small, or zoomed in too far, for {project.paper}.</span></p>
						<a class="button" href={fix(s)} aria-label="Change photo for {s.name}">Change photo</a>
					</div>
				{/each}
				{#each failed as f (f.page)}
					<div class="row"><p><b>{pageName(f.page)}</b><span class="small">{f.warn}</span></p></div>
				{/each}

				<details class="dates">
					<summary>
						<b>{count(family, 'family date', 'family dates')}{holidays ? ` and ${count(holidays, 'bank holiday', 'bank holidays')}` : ''}</b>
						<span class="read">Read them through</span>
					</summary>
					{#each months as m (m.name)}
						<h3>{m.name}</h3>
						<ul>
							{#each m.items as e, n (n)}
								<li class:plain={e.kind === 'holiday' || e.kind === 'extra'}><span>{e.day} {weekday(e)}</span>{e.label}</li>
							{/each}
						</ul>
					{/each}
					{#if others}<p class="small">Includes {count(others, 'other day', 'other days')}, such as Mother's Day.</p>{/if}
					<p class="small">Something wrong? Put it right in <a href="/dates">Key dates</a>.</p>
				</details>

				<div class="actions">
					{#if current && !making}
						<a class="button primary" href="/api/renders/{current.id}/pdf">Download the PDF</a>
						<span class="small">Made {when(current.created_at)} · {mb(current.bytes)}</span>
					{:else}
						<button class="primary" aria-disabled={making} onclick={makePdf}>{making ? 'Making the PDF…' : 'Make the PDF'}</button>
						<span class="small">{making ? '' : empty.length ? 'You can make it with gaps, as a draft.' : 'It takes a minute or two.'}</span>
					{/if}
				</div>
				{#if making && job}<progress max="100" value={job.progress} aria-label="Making the PDF"></progress>{/if}
				<p class="small" role="status">{making ? job?.message : job?.status === 'done' ? 'Your PDF is ready.' : ''}</p>
				{#if current?.message && !making}<p>{current.message}.</p>{/if}
				<p class="err" role="alert">{error || (job?.status === 'failed' ? `The PDF couldn't be made: ${job.error}` : '')}</p>

				<div class="card">
					<h3>What to tell the printer</h3>
					<dl>
						<dt>Size</dt><dd>{project.paper} {turned ? 'landscape' : 'portrait'}, {project.layout === 'spread' ? 26 : 13} pages</dd>
						<dt>Sides</dt><dd>{project.layout === 'spread' ? 'Double-sided' : 'Single-sided'}</dd>
						<dt>Binding</dt><dd>Wire, along the top ({turned ? 'long' : 'short'}) edge</dd>
						<dt>Bleed</dt><dd>{project.bleed ? `3 mm on every side (${pageSize(project)})` : `None (${pageSize(project)})`}</dd>
					</dl>
					<p class="small">Order one copy first and check the dates before ordering the rest.</p>
				</div>

				{#if pdfs[0]?.stale}
					<p><b>Last PDF: out of date.</b> Made {when(pdfs[0].created_at)}, before your latest changes. <a href="/api/renders/{pdfs[0].id}/pdf">Download anyway</a></p>
				{/if}
				{#if pdfs.length > 1}
					<details class="older">
						<summary>Earlier PDFs ({pdfs.length - 1})</summary>
						{#each pdfs.slice(1) as r (r.id)}
							<p><a href="/api/renders/{r.id}/pdf">{when(r.created_at)}</a> <span class="small">{mb(r.bytes)}{r.stale ? ' · out of date' : ''}</span></p>
						{/each}
					</details>
				{/if}
			</div>
		</div>
	{:else if error}
		<p class="err" role="alert">{error}</p>
	{/if}
</main>

<style>
	.head { display: flex; flex-wrap: wrap; align-items: baseline; gap: 4px 18px; padding-bottom: 14px; margin-bottom: 22px; border-bottom: 1px solid var(--line); }
	.head h1 { font-size: 30px; color: light-dark(var(--plum), #e7d4f2); }
	.head .small { margin-left: auto; }
	.cols { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 400px); gap: clamp(20px, 3vw, 40px); align-items: start; }
	.sheet { list-style: none; margin: 0; padding: 0; display: grid; grid-template-columns: repeat(auto-fill, minmax(150px, 1fr)); gap: 18px 16px; }
	.sheet.wide { grid-template-columns: repeat(auto-fill, minmax(190px, 1fr)); }
	.sheet a { display: block; color: var(--ink); text-decoration: none; }
	.pic { display: block; background: var(--panel); border-radius: 3px; box-shadow: 0 2px 9px rgba(42, 16, 58, 0.2); min-height: 120px; }
	.pic img { display: block; width: 100%; border-radius: 3px; }
	.sheet a:hover .pic { box-shadow: 0 4px 16px rgba(42, 16, 58, 0.35); }
	.flag .pic { outline: 3px solid var(--coral); outline-offset: 2px; }
	.name { display: block; margin-top: 8px; font-size: 15px; font-weight: 600; }
	.side h2 { font-size: 26px; }
	.row { display: flex; align-items: center; justify-content: space-between; gap: 12px; padding: 12px 0; border-bottom: 1px solid var(--line); }
	.row p { margin: 0; }
	.row .small { display: block; }
	.row .button { flex: none; }
	summary { cursor: pointer; min-height: 44px; padding: 10px 0; }
	.dates { border-bottom: 1px solid var(--line); }
	.dates[open] { padding-bottom: 14px; }
	.read { display: block; width: fit-content; margin-left: 18px; text-decoration: underline; font-size: 15px; }
	.dates h3 { font: 700 14px Figtree, sans-serif; color: var(--mute); margin: 12px 0 2px; }
	.dates ul { list-style: none; margin: 0; padding: 0; }
	.dates li { display: grid; grid-template-columns: 60px minmax(0, 1fr); gap: 8px; font-size: 15px; padding: 3px 0; overflow-wrap: anywhere; }
	.dates li span { font-weight: 700; font-variant-numeric: tabular-nums; }
	.dates li.plain, .dates li.plain span { color: var(--mute); font-weight: 400; }
	button[aria-disabled='true'] { opacity: 0.6; cursor: default; }
	progress { width: 100%; accent-color: var(--coral); margin-top: 10px; }
	.card { margin: 18px 0; }
	.card h3 { margin-top: 0; }
	dl { display: grid; grid-template-columns: 80px minmax(0, 1fr); gap: 5px 10px; margin: 10px 0 14px; }
	dt { color: var(--mute); }
	dd { margin: 0; font-weight: 600; }
	.card p { margin: 0; }
	.older summary { font-weight: 600; font-size: 14px; color: var(--mute); }
	.older p { margin: 0 0 6px; }
	@media (max-width: 900px) {
		.cols { grid-template-columns: minmax(0, 1fr); }
		.side { order: -1; }
		.sheet { grid-template-columns: repeat(auto-fill, minmax(130px, 1fr)); }
	}
</style>
