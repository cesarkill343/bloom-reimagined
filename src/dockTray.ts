import type { TrayApp } from "./dockApps";

/**
 * The apps the dock's tray zone shows: every app with a notification icon, in
 * the order Windows gives, once each, and never Bloom itself.
 */
export function trayZoneApps(tray: TrayApp[]): TrayApp[] {
	const seen = new Set<string>();
	return tray.filter((app) => {
		const path = app.path.toLowerCase();
		if (app.tray_ids.length === 0 || path.endsWith("\\bloom.exe") || seen.has(path)) {
			return false;
		}
		seen.add(path);
		return true;
	});
}
