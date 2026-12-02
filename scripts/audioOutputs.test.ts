import { expect, test } from "bun:test";
import { markDefault, type AudioOutput } from "../src/audioOutputs";

const list: AudioOutput[] = [
	{ id: "a", name: "Altavoces", form: "speakers", isDefault: true },
	{ id: "b", name: "Audífonos", form: "headphones", isDefault: false }
];

test("markDefault moves the mark without mutating", () => {
	const next = markDefault(list, "b");
	expect(next.map((o) => o.isDefault)).toEqual([false, true]);
	expect(list[0].isDefault).toBe(true);
});

test("markDefault with unknown id leaves nothing marked", () => {
	expect(markDefault(list, "zzz").some((o) => o.isDefault)).toBe(false);
});

import { batteryFor, shortOutputName } from "../src/audioOutputs";

test("shortOutputName drops Windows' driver boilerplate", () => {
	expect(shortOutputName("Altavoces (Realtek(R) Audio)")).toBe("Altavoces · Realtek");
	expect(shortOutputName("LG ULTRAGEAR (NVIDIA High Definition Audio)")).toBe(
		"LG ULTRAGEAR · NVIDIA"
	);
	expect(shortOutputName("Auriculares (WH-1000XM4 Stereo)")).toBe("Auriculares · WH-1000XM4");
	expect(shortOutputName("Speakers (2- High Definition Audio Device)")).toBe("Speakers");
	expect(shortOutputName("Monitor")).toBe("Monitor");
	expect(shortOutputName("")).toBe("");
});

test("batteryFor finds a connected Bluetooth device named in the output", () => {
	const bt = [
		{ name: "WH-1000XM4", connected: true, battery: 80 },
		{ name: "Mouse", connected: true, battery: 50 },
		{ name: "Buds", connected: false, battery: 30 }
	];
	expect(batteryFor("Auriculares (WH-1000XM4 Stereo)", bt)).toBe(80);
	expect(batteryFor("Altavoces (Buds)", bt)).toBe(null);
	expect(batteryFor("Altavoces (Realtek(R) Audio)", bt)).toBe(null);
	expect(batteryFor("Auriculares (WH-1000XM4)", null)).toBe(null);
});
