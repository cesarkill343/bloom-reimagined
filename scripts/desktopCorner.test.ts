import { expect, test } from "bun:test";
import { parseDesktopCornerMode } from "../src/desktopCorner";

test("desktop corner mode parsing", () => {
	expect(parseDesktopCornerMode("hotcorner")).toBe("hotcorner");
	expect(parseDesktopCornerMode("off")).toBe("off");
	expect(parseDesktopCornerMode(null)).toBe("button");
	expect(parseDesktopCornerMode("Button ")).toBe("button");
	expect(parseDesktopCornerMode(42)).toBe("button");
});
