/** Space between the end of the text and its copy coming in behind it, px. */
export const TICKER_GAP = 48;
/** How fast the text travels, px per second: readable, like an LED sign. */
export const TICKER_SPEED = 40;
/** Shortest loop, so a text barely too long doesn't flick past. */
const TICKER_MIN_SECONDS = 4;

/** Seconds for one loop of a text `textWidth` px wide. */
export function tickerDuration(textWidth: number): number {
	return Math.max(TICKER_MIN_SECONDS, (textWidth + TICKER_GAP) / TICKER_SPEED);
}
