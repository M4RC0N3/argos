// The sums of Ver todas. One number, from 0 (the sheet) to 1 (every card), drives the whole flight:
// a pinch moves it with the fingers, and on its own it runs toward a goal by real time, never by
// frames, so a slow window lands at the same moment.

/** How long the paused animations are; `progress × FLIGHT_MS` is where they stand. */
export const FLIGHT_MS = 800;
/** Let go of a pinch past this and it goes on to the cards; before it, back to the sheet. */
export const LAND_AT = 0.42;
/** How quickly it closes on its goal. */
export const FLIGHT_TAU = 125;

/** The longest step a frame may count: a pause of the window never jumps to the end. */
const LONGEST_STEP = 160;
/** How close to the goal is the goal. */
const THERE = 0.002;
/** How far a pinch moves it for each unit of scale. */
const PINCH = 1.6;
/** How much wheel of a pinch crosses the whole flight. */
const WHEEL = 240;

const between = (v: number) => Math.max(0, Math.min(1, v));

/** Where it stands after `dtMs` of running toward `goal`; with reduced motion, at the goal. */
export function stepProgress(prog: number, goal: number, dtMs: number, motion: boolean): number {
	if (!motion) return goal;
	const dt = Math.max(0, Math.min(LONGEST_STEP, dtMs));
	const next = prog + (goal - prog) * (1 - Math.exp(-dt / FLIGHT_TAU));
	return Math.abs(goal - next) < THERE ? goal : next;
}

/** Where a pinch that began at `from` stands at `scale`: fingers together open the cards. */
export const pinchProgress = (from: number, scale: number) => between(from + (1 - scale) * PINCH);

/** The same for the wheel a pinch gives where the system sends one. */
export const wheelProgress = (prog: number, deltaY: number) => between(prog + deltaY / WHEEL);

/** The side a pinch let go lands on. */
export const landingGoal = (prog: number): 0 | 1 => (prog > LAND_AT ? 1 : 0);
