// The app's easing curves, as functions Svelte transitions can use.
// Svelte transitions cannot read CSS variables, so these mirror the tokens in
// app.css (--ease, --ease-out) exactly.

/** Solves a CSS cubic-bezier easing, the same curve the tokens name. */
function bezier(x1: number, y1: number, x2: number, y2: number): (t: number) => number {
	const cx = 3 * x1;
	const bx = 3 * (x2 - x1) - cx;
	const ax = 1 - cx - bx;
	const cy = 3 * y1;
	const by = 3 * (y2 - y1) - cy;
	const ay = 1 - cy - by;
	const sampleX = (t: number) => ((ax * t + bx) * t + cx) * t;
	const sampleY = (t: number) => ((ay * t + by) * t + cy) * t;
	const slopeX = (t: number) => (3 * ax * t + 2 * bx) * t + cx;
	return (x: number) => {
		// Newton's method: find the t whose x matches the requested progress.
		let t = x;
		for (let i = 0; i < 6; i++) {
			const dx = sampleX(t) - x;
			if (Math.abs(dx) < 1e-5) break;
			const slope = slopeX(t);
			if (Math.abs(slope) < 1e-6) break;
			t -= dx / slope;
		}
		return sampleY(t < 0 ? 0 : t > 1 ? 1 : t);
	};
}

/** --ease: cubic-bezier(0.2, 0.7, 0.2, 1) */
export const ease = bezier(0.2, 0.7, 0.2, 1);

/** --ease-out: cubic-bezier(0.16, 1, 0.3, 1) */
export const easeOut = bezier(0.16, 1, 0.3, 1);
