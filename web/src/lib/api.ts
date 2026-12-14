import { session } from './session.svelte.ts';

export interface User {
	id: string;
	name: string;
	email: string;
	connected: boolean;
}

export interface Status {
	setup_done: boolean;
	immich_url: string | null;
	prefill_url: string | null;
	/** Which sign-in options the server offers: both (default), or only one. */
	auth_mode: 'immich' | 'apikey' | 'both';
	user: User | null;
	region: string;
	/** Text margins for printing, in millimetres. */
	margins: { safe_mm: number; bind_safe_mm: number };
}

export type Kind = 'birthday' | 'anniversary' | 'event' | 'once';

export const KINDS: [Kind, string][] = [
	['birthday', 'Birthday'],
	['anniversary', 'Anniversary'],
	['event', 'Every year'],
	['once', 'One-off']
];

export interface KeyDate {
	id: string;
	name: string;
	kind: Kind;
	month: number;
	day: number;
	start_year: number | null;
	colour: string | null;
	show: boolean;
	overrides: { year: number; label: string | null; hidden: boolean }[];
}

/** A date as it prints in one year's calendar. */
export interface YearEvent {
	/** The key date it comes from; null for holidays and other days. */
	id: string | null;
	month: number;
	day: number;
	label: string;
	kind: Kind | 'holiday' | 'extra';
	colour: string | null;
}

export interface Crop {
	x: number;
	y: number;
	w: number;
	h: number;
}

/** One photo slot in a page's layout. */
export interface Slot {
	page: number;
	slot: number;
	source: 'immich' | 'upload' | null;
	asset_id?: string | null;
	upload_id?: string | null;
	picked_by_name?: string | null;
	asset_w?: number | null;
	asset_h?: number | null;
	crop_x: number;
	crop_y: number;
	crop_w: number;
	crop_h: number;
	/** Too few pixels to print sharply at this size and crop. */
	blurry?: boolean;
	/** The slot's printed size, width and height in millimetres. */
	box_mm: [number, number];
	/** Where it sits on the preview: x, y, width and height as fractions. */
	rect: [number, number, number, number];
}

/** An uploaded background: fill the page and trim the rest, reshape to fit, or show all of it. */
export type BackgroundFit = 'cover' | 'stretch' | 'contain';

export interface Page {
	page: number;
	photo_layout: string;
	/** null: the calendar's background. */
	theme: string | null;
	background_upload_id: string | null;
	/** null: the calendar's. */
	background_fit: BackgroundFit | null;
	note: string | null;
	/** null: the month name (cover: the calendar's name). */
	title_text: string | null;
	title_pos: string;
	title_style: string;
	title_ink: 'light' | 'dark';
	/** Photos set in from the edges, with the background round them. */
	framed: boolean;
	slots: Slot[];
}

export interface Layout {
	key: string;
	label: string;
	/** Slot rectangles [x, y, w, h] as fractions of the photo area. */
	rects: [number, number, number, number][];
}

export interface Render {
	id: string;
	status: 'queued' | 'running' | 'done' | 'failed';
	progress: number;
	message: string | null;
	bytes: number | null;
	created_at: string;
	error: string | null;
	/** Made before the calendar, its dates or the print settings last changed. */
	stale?: boolean;
}

export interface Project {
	id: string;
	name: string;
	year: number;
	paper: 'A5' | 'A4' | 'A3';
	week_start: number;
	title: string;
	theme: string;
	theme_strength: 'soft' | 'bold';
	background_upload_id: string | null;
	background_fit: BackgroundFit;
	bleed: boolean;
	/** 'photo-top': one page a month. 'spread': photo page above the binding, dates page below. */
	layout: 'photo-top' | 'spread';
	/** Landscape pages; only used with two pages a month. */
	landscape: boolean;
	show_holidays: boolean;
	show_extras: boolean;
	updated_at: string;
	pages: Page[];
	renders: Render[];
	photos?: number;
	last_render?: { id: string; at: string; stale: boolean } | null;
}

export interface Asset {
	id: string;
	file_name: string;
	taken: string | null;
	width: number | null;
	height: number | null;
}

export const MONTHS = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'];

export const pageName = (i: number) => (i === 0 ? 'Cover' : MONTHS[i - 1]);

/** Every photo frame in the calendar, and whether it needs a look before printing. */
export const photoSpots = (p: Project) =>
	p.pages.flatMap((pg, i) => pg.slots.map((s) => ({ page: i, slot: s.slot, empty: !s.source, blurry: !!s.blurry, name: pageName(i) + (pg.slots.length > 1 ? `, photo ${s.slot + 1}` : '') })));

/** A page's label in lists of pages: something to look at, or nothing. */
export const pageFlag = (spots: ReturnType<typeof photoSpots>, i: number) => {
	const here = spots.filter((s) => s.page === i);
	return here.some((s) => s.empty) ? 'Empty' : here.some((s) => s.blurry) ? 'Blurry' : '';
};

/** Size of each PDF page, e.g. "210 × 297 mm", with the bleed if it's on. */
export function pageSize(p: Project, bleed = p.bleed): string {
	const [w, h] = { A5: [148, 210], A4: [210, 297], A3: [297, 420] }[p.paper];
	const [x, y] = p.layout === 'spread' && p.landscape ? [h, w] : [w, h];
	return bleed ? `${x + 6} × ${y + 6} mm` : `${x} × ${y} mm`;
}

export class ApiError extends Error {
	constructor(
		public status: number,
		message: string
	) {
		super(message);
	}
}

/** Calls the server. Every write carries the CSRF header the server checks. */
export async function api<T = unknown>(path: string, opts: { method?: string; body?: unknown; raw?: BodyInit } = {}): Promise<T> {
	const method = opts.method ?? (opts.body !== undefined || opts.raw !== undefined ? 'POST' : 'GET');
	const headers: Record<string, string> = {};
	if (method !== 'GET') headers['X-Requested-With'] = 'kinfolio';
	let body = opts.raw;
	if (opts.body !== undefined) {
		headers['Content-Type'] = 'application/json';
		body = JSON.stringify(opts.body);
	}
	const r = await fetch('/api' + path, { method, headers, body });
	if (!r.ok) {
		let msg = r.statusText;
		try {
			msg = (await r.json()).error ?? msg;
		} catch {
			/* not JSON */
		}
		// 401: not signed in. 409: the Immich key has stopped working.
		// Say so in the session and the layout shows the sign-in screen, which explains why.
		if (session.status?.user && !path.startsWith('/auth/')) {
			if (r.status === 401) session.status.user = null;
			else if (r.status === 409) session.status.user.connected = false;
		}
		throw new ApiError(r.status, msg);
	}
	if (r.status === 204) return undefined as T;
	return ((r.headers.get('content-type') ?? '').includes('json') ? r.json() : r.text()) as Promise<T>;
}

export function errorText(e: unknown): string {
	// fetch throws a TypeError when it can't reach the server at all.
	if (e instanceof TypeError) return "Couldn't reach Kinfolio. Check your connection, then try again.";
	return e instanceof Error ? e.message : String(e);
}

export function thumbUrl(p: Slot, size: 'thumbnail' | 'preview' = 'thumbnail'): string | null {
	if (p.source === 'immich' && p.asset_id) return `/api/immich/thumb/${p.asset_id}?size=${size}`;
	if (p.source === 'upload' && p.upload_id) return `/api/uploads/${p.upload_id}/image`;
	return null;
}
