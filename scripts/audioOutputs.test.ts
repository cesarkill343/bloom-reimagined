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
