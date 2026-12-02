import { expect, test } from "bun:test";
import { isNotchHidden } from "../src/notchVisibility";

const base = {
	revealing: false,
	agentAlertShowing: false,
	deviceAlertOnScreen: false,
	notchMode: "peek",
	isOverlapped: false,
	interacting: false,
	eventPeek: false
};

test("peek hides an agent alert until the pointer comes", () => {
	expect(isNotchHidden({ ...base, agentAlertShowing: true })).toBe(true);
	expect(isNotchHidden({ ...base, agentAlertShowing: true, interacting: true })).toBe(false);
});

test("smart and fixed still show an agent alert", () => {
	expect(
		isNotchHidden({ ...base, notchMode: "smart", isOverlapped: true, agentAlertShowing: true })
	).toBe(false);
	expect(isNotchHidden({ ...base, notchMode: "fixed", agentAlertShowing: true })).toBe(false);
});

test("an event peek or a device alert shows the peek notch", () => {
	expect(isNotchHidden({ ...base, eventPeek: true })).toBe(false);
	expect(isNotchHidden({ ...base, deviceAlertOnScreen: true })).toBe(false);
	expect(isNotchHidden(base)).toBe(true);
});
