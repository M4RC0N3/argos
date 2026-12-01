// The Cem olhos mark: one eye made of a hundred eyes, born from the centre on the golden angle, in
// the colours of a peacock feather. Below 96 px the hundred become fewer (55, 34, 21, 13, 8), so
// every size is its own drawing, and the mark stays an eye in the Dock at 1x.

const GOLDEN_ANGLE = Math.PI * (3 - Math.sqrt(5));
const IRIS = [
	[0, '#f3e4b6'],
	[0.2, '#e3c98d'],
	[0.46, '#93cbc2'],
	[0.68, '#6fb0a8'],
	[0.86, '#d98b5f'],
	[1, '#c26f46']
];

const lerp = (a, b, t) => a + (b - a) * t;
const channels = (c) => [1, 3, 5].map((i) => parseInt(c.slice(i, i + 2), 16));

function ramp(t) {
	const at = Math.min(1, Math.max(0, t));
	for (let i = 1; i < IRIS.length; i++) {
		const [p0, c0] = IRIS[i - 1];
		const [p1, c1] = IRIS[i];
		if (at <= p1) {
			const u = (at - p0) / (p1 - p0);
			const a = channels(c0);
			const b = channels(c1);
			return `rgb(${a.map((v, k) => Math.round(lerp(v, b[k], u))).join(' ')})`;
		}
	}
	return IRIS[IRIS.length - 1][1];
}

/** The body of a macOS icon: a superellipse with Apple's 100 px margin on a 1024 canvas. */
function body(margin = 100, side = 1024, power = 5) {
	const a = (side - 2 * margin) / 2;
	const c = side / 2;
	let d = '';
	for (let i = 0; i <= 240; i++) {
		const th = (i / 240) * 2 * Math.PI;
		const co = Math.cos(th);
		const si = Math.sin(th);
		const x = c + a * Math.sign(co) * Math.abs(co) ** (2 / power);
		const y = c + a * Math.sign(si) * Math.abs(si) ** (2 / power);
		d += `${i ? 'L' : 'M'}${x.toFixed(1)},${y.toFixed(1)}`;
	}
	return `${d}Z`;
}

function almond(len, tall) {
	const w = len / 2;
	const h = len * tall * 1.36;
	return `M${-w},0C${-w * 0.45},${-h} ${w * 0.45},${-h} ${w},0C${w * 0.45},${h} ${-w * 0.45},${h} ${-w},0Z`;
}

const hole = (r) => `M${-r},0A${r},${r} 0 1,0 ${r},0A${r},${r} 0 1,0 ${-r},0Z`;

const eyesAt = (size) =>
	size >= 96 ? 100 : size >= 56 ? 55 : size >= 40 ? 34 : size >= 28 ? 21 : size >= 20 ? 13 : 8;

/** The icon drawn for `size` px, as an SVG document. */
export function icon(size) {
	const count = eyesAt(size);
	const R = size < 28 ? 404 : size < 56 ? 392 : 366;
	const k0 = count * 0.17;
	const rmin = R * Math.sqrt(k0 / (count - 1 + k0));
	const pupil = rmin * 0.8;
	const disc = R * 1.13;
	let eyes = '';
	let fibres = '';
	for (let i = 0; i < count; i++) {
		const r = R * Math.sqrt((i + k0) / (count - 1 + k0));
		const th = i * GOLDEN_ANGLE;
		const x = 512 + r * Math.cos(th);
		const y = 512 + r * Math.sin(th);
		const t = (r - rmin) / (R - rmin);
		const len = lerp(36, 74, t) * Math.sqrt(100 / count) * (size < 56 ? 1.1 : 1);
		const turn = (th * 180) / Math.PI + 26;
		const shape = almond(len, 0.29) + (size >= 96 ? hole(len * 0.15) : '');
		if (size >= 96) {
			const from = th - 0.62;
			const mid = (pupil + r) / 2;
			fibres += `<path d="M${(512 + pupil * Math.cos(from)).toFixed(1)},${(512 + pupil * Math.sin(from)).toFixed(1)}Q${(512 + mid * Math.cos(th - 0.18)).toFixed(1)},${(512 + mid * Math.sin(th - 0.18)).toFixed(1)} ${x.toFixed(1)},${y.toFixed(1)}" fill="none" stroke="${ramp(t)}" stroke-width="${lerp(3.4, 2.2, t).toFixed(1)}" opacity=".5"/>`;
		}
		eyes += `<path transform="translate(${x.toFixed(1)} ${y.toFixed(1)}) rotate(${turn.toFixed(1)})" fill-rule="evenodd" d="${shape}" fill="${ramp(t)}"/>`;
	}
	const gx = 512 - pupil * 0.34;
	const gy = 512 - pupil * 0.36;
	const gleam =
		size >= 48
			? `<ellipse cx="${gx}" cy="${gy}" rx="${pupil * 0.21}" ry="${pupil * 0.14}" fill="#f6efe2" opacity=".88" transform="rotate(-32 ${gx} ${gy})"/>`
			: '';
	const shape = body();
	const box = size <= 24 ? '76 76 872 872' : '0 0 1024 1024';
	return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="${box}" width="${size}" height="${size}" role="img" aria-labelledby="argos-title"><title id="argos-title">Argos</title><defs>
<linearGradient id="ground" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#332e28"/><stop offset="1" stop-color="#1b1815"/></linearGradient>
<linearGradient id="edge" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#fff" stop-opacity=".2"/><stop offset=".35" stop-color="#fff" stop-opacity=".03"/><stop offset="1" stop-color="#000" stop-opacity=".3"/></linearGradient>
<radialGradient id="iris" gradientUnits="userSpaceOnUse" cx="512" cy="512" r="${disc}"><stop offset=".18" stop-color="#d7b873"/><stop offset=".3" stop-color="#7f9d78"/><stop offset=".44" stop-color="#2f7470"/><stop offset=".64" stop-color="#1f4c4b"/><stop offset=".8" stop-color="#6c432b"/><stop offset=".93" stop-color="#a65f3a"/><stop offset="1" stop-color="#a65f3a" stop-opacity="0"/></radialGradient>
<radialGradient id="pupil" cx=".42" cy=".38" r=".72"><stop offset="0" stop-color="#2c2720"/><stop offset="1" stop-color="#0d0b09"/></radialGradient>
<clipPath id="shape"><path d="${shape}"/></clipPath></defs>
<path d="${shape}" fill="url(#ground)"/><g clip-path="url(#shape)"><circle cx="512" cy="512" r="${disc}" fill="url(#iris)"/>${fibres}${eyes}<circle cx="512" cy="512" r="${pupil.toFixed(1)}" fill="url(#pupil)"/>${gleam}</g>
<path d="${shape}" fill="none" stroke="url(#edge)" stroke-width="${size < 48 ? 0 : 5}"/></svg>`;
}
