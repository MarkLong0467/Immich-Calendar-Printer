import type { Crop, Slot } from './api';

/**
 * The crop (fractions of the photo) that fills a frame of aspect `frame` (w/h),
 * zoomed in by `zoom` around centre (cx, cy), kept inside the photo.
 */
export function coverCrop(photo: number, frame: number, zoom: number, cx: number, cy: number): Crop {
	let w = 1;
	let h = 1;
	if (photo > frame) w = frame / photo;
	else h = photo / frame;
	w /= zoom;
	h /= zoom;
	const x = Math.min(1 - w, Math.max(0, cx - w / 2));
	const y = Math.min(1 - h, Math.max(0, cy - h / 2));
	return { x, y, w, h };
}

/** Dots per inch the crop will print at, from the full-size photo's pixel width. */
export function printDpi(row: Slot, preview: { w: number; h: number }, crop: Crop): number | null {
	let fw = row.asset_w;
	let fh = row.asset_h;
	if (!fw || !fh) return null;
	// Immich may report width/height before EXIF rotation; match the preview's orientation.
	if (fw > fh !== preview.w > preview.h) [fw, fh] = [fh, fw];
	return Math.round((fw * crop.w) / (row.box_mm[0] / 25.4));
}
