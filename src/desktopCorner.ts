/** What the bottom-right corner does: `bloom-desktop-corner`. */
export type DesktopCornerMode = "button" | "hotcorner" | "off";

export function parseDesktopCornerMode(raw: unknown): DesktopCornerMode {
	if (raw === "hotcorner" || raw === "off") return raw;
	return "button";
}
