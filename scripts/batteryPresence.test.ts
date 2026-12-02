import { expect, test } from "bun:test";
import { availableWidgetIds } from "../src/batteryPresence";

const all = ["weather", "battery", "cpu", "ram"];

test("a PC without a battery is not offered the battery widget", () => {
	expect(availableWidgetIds(all, false)).toEqual(["weather", "cpu", "ram"]);
});

test("a laptop, or a PC not checked yet, keeps every widget", () => {
	expect(availableWidgetIds(all, true)).toEqual(all);
	expect(availableWidgetIds(all, null)).toEqual(all);
});
