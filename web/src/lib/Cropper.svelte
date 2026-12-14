<script lang="ts">
	import { thumbUrl, type Crop, type Slot } from './api';
	import { coverCrop, printDpi } from './crop';

	let { row, onsave, onclose }: { row: Slot; onsave: (c: Crop) => void; onclose: () => void } = $props();

	let dlg: HTMLDialogElement;
	let frame: HTMLDivElement;
	const aspect = $derived(row.box_mm[0] / row.box_mm[1]);
	let natural = $state<{ w: number; h: number } | null>(null);
	let zoom = $state(1);
	// Centre of the visible area, as fractions of the photo.
	let cx = $state(0.5);
	let cy = $state(0.5);

	$effect(() => {
		dlg.showModal();
	});

	function loaded(e: Event) {
		const img = e.currentTarget as HTMLImageElement;
		natural = { w: img.naturalWidth, h: img.naturalHeight };
		// Start from the saved crop.
		const base = coverCrop(natural.w / natural.h, aspect, 1, 0.5, 0.5);
		zoom = Math.min(4, Math.max(1, base.w / Math.max(row.crop_w, 0.02)));
		cx = row.crop_x + row.crop_w / 2;
		cy = row.crop_y + row.crop_h / 2;
	}

	const crop = $derived(natural ? coverCrop(natural.w / natural.h, aspect, zoom, cx, cy) : null);
	const dpi = $derived(crop && natural ? printDpi(row, natural, crop) : null);

	let drag: { x: number; y: number } | null = null;
	function down(e: PointerEvent) {
		drag = { x: e.clientX, y: e.clientY };
		frame.setPointerCapture(e.pointerId);
	}
	function move(e: PointerEvent) {
		if (!drag || !crop) return;
		pan(-(e.clientX - drag.x) / frame.clientWidth, -(e.clientY - drag.y) / frame.clientHeight);
		drag = { x: e.clientX, y: e.clientY };
	}
	function pan(fx: number, fy: number) {
		if (!crop) return;
		cx = Math.min(1 - crop.w / 2, Math.max(crop.w / 2, cx + fx * crop.w));
		cy = Math.min(1 - crop.h / 2, Math.max(crop.h / 2, cy + fy * crop.h));
	}
	function key(e: KeyboardEvent) {
		const step = 0.05;
		const moves: Record<string, [number, number]> = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, -step], ArrowDown: [0, step] };
		if (moves[e.key]) {
			e.preventDefault();
			pan(...moves[e.key]);
		}
	}
</script>

<dialog bind:this={dlg} onclose={onclose} aria-labelledby="crop-title">
	<div class="dialog-head">
		<h3 id="crop-title">Position the photo</h3>
		<button class="quiet" onclick={() => dlg.close()}>Cancel</button>
	</div>
	<p class="small">Drag the photo, or use the arrow keys, to choose what shows. The frame is the shape of the photo on the printed page.</p>
	<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
	<div
		class="frame"
		bind:this={frame}
		style:aspect-ratio={aspect}
		style:width={`min(100%, max(160px, 92vh - 340px) * ${aspect})`}
		onpointerdown={down}
		onpointermove={move}
		onpointerup={() => (drag = null)}
		onkeydown={key}
		tabindex="0"
		role="application"
		aria-label="Photo position. Use arrow keys to move."
	>
		<img
			src={thumbUrl(row, 'preview')}
			alt=""
			onload={loaded}
			draggable="false"
			style:width={crop ? `${100 / crop.w}%` : '100%'}
			style:height={crop ? `${100 / crop.h}%` : 'auto'}
			style:left={crop ? `${(-crop.x / crop.w) * 100}%` : '0'}
			style:top={crop ? `${(-crop.y / crop.h) * 100}%` : '0'}
		/>
	</div>
	<label>Zoom <input type="range" min="1" max="4" step="0.01" bind:value={zoom} oninput={() => pan(0, 0)} /></label>
	{#if dpi !== null}
		{#if dpi < 150}
			<p class="err">This may print blurry (about {dpi} dots per inch). Zoom out or choose a larger photo.</p>
		{:else}
			<p class="small">Prints at about {dpi} dots per inch{dpi >= 250 ? ', which is sharp' : ', which is fine'}.</p>
		{/if}
	{/if}
	<div class="actions">
		<button class="primary" disabled={!crop} onclick={() => {
				const c = crop;
				dlg.close();
				if (c) onsave(c);
			}}>Save position</button>
	</div>
</dialog>

<style>
	dialog { width: min(760px, 96vw); }
	/* On a very short screen the button stays in view. */
	.actions { position: sticky; bottom: -20px; background: var(--bg); padding: 8px 0 20px; margin-bottom: -20px; }
	.frame { position: relative; overflow: hidden; margin: 8px auto 0; background: #222; cursor: grab; touch-action: none; border-radius: 4px; }
	.frame:active { cursor: grabbing; }
	.frame img { position: absolute; max-width: none; user-select: none; pointer-events: none; }
</style>
