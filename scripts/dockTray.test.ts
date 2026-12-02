import { expect, test } from "bun:test";
import { trayZoneApps } from "../src/dockTray";

const app = (name: string, path: string, ids = ["id-" + name]) => ({
	name,
	path,
	tray_ids: ids,
	window_handles: []
});

test("the tray zone keeps Windows' order and leaves Bloom out", () => {
	const tray = [
		app("Discord", "C:\\Apps\\Discord.exe"),
		app("Bloom", "C:\\Users\\me\\AppData\\Local\\bloom\\bloom.exe"),
		app("Steam", "C:\\Steam\\steam.exe")
	];
	expect(trayZoneApps(tray).map((a) => a.name)).toEqual(["Discord", "Steam"]);
});

test("an app without a tray icon, or listed twice, shows once at most", () => {
	const tray = [
		app("Ghost", "C:\\x\\ghost.exe", []),
		app("Steam", "C:\\Steam\\steam.exe"),
		app("Steam", "c:\\steam\\STEAM.EXE")
	];
	expect(trayZoneApps(tray).map((a) => a.name)).toEqual(["Steam"]);
});
