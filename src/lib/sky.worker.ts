// The sky's sums, off the page: a terminal never waits for a cloud.
import { renderSky } from './sky';

export interface SkyRequest {
	hour: number;
	width: number;
	height: number;
	seed: number;
}

const worker = self as unknown as Worker;

worker.onmessage = (e: MessageEvent<SkyRequest>) => {
	const { hour, width, height, seed } = e.data;
	const { base, clouds } = renderSky(hour, width, height, seed);
	worker.postMessage({ width, height, base, clouds }, [base.buffer, clouds.buffer]);
};
