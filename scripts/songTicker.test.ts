import { expect, test } from "bun:test";
import { tickerDuration, TICKER_GAP, TICKER_SPEED } from "../src/songTicker";

test("the ticker moves at a steady speed whatever the text length", () => {
	// One loop travels the text plus the gap before its copy.
	expect(tickerDuration(300)).toBeCloseTo((300 + TICKER_GAP) / TICKER_SPEED);
	expect(tickerDuration(900) / tickerDuration(300)).toBeCloseTo(
		(900 + TICKER_GAP) / (300 + TICKER_GAP)
	);
});

test("a very short loop is never a blur", () => {
	expect(tickerDuration(1)).toBeGreaterThanOrEqual(4);
});
