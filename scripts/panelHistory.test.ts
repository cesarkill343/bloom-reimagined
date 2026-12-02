import { expect, test } from "bun:test";
import { goBack, recordMove, PANEL_HISTORY_LIMIT } from "../src/panelHistory";

test("moving between panels remembers where you came from", () => {
	let h: string[] = [];
	h = recordMove(h, "calendar", "music");
	h = recordMove(h, "music", "command-center");
	expect(h).toEqual(["calendar", "music"]);
});

test("going back returns the previous panel, one step at a time", () => {
	const first = goBack(["calendar", "music"]);
	expect(first).toEqual({ target: "music", history: ["calendar"] });
	expect(goBack(first.history)).toEqual({ target: "calendar", history: [] });
	expect(goBack([])).toEqual({ target: null, history: [] });
});

test("staying on the same panel records nothing", () => {
	expect(recordMove(["calendar"], "music", "music")).toEqual(["calendar"]);
});

test("the history stays short", () => {
	let h: string[] = [];
	for (let i = 0; i < PANEL_HISTORY_LIMIT + 5; i++) h = recordMove(h, `p${i}`, `p${i + 1}`);
	expect(h.length).toBe(PANEL_HISTORY_LIMIT);
	expect(h.at(-1)).toBe(`p${PANEL_HISTORY_LIMIT + 4}`);
});
