import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

/**
 * The status widgets Settings offers: no battery widget on a PC that has no
 * battery. `hasBattery` null = not known yet, which offers everything.
 */
export function availableWidgetIds(ids: string[], hasBattery: boolean | null): string[] {
	return hasBattery === false ? ids.filter((id) => id !== "battery") : ids;
}

/** Whether this PC has a battery: null until Windows has answered. */
export function useHasBattery(): boolean | null {
	const [present, setPresent] = useState<boolean | null>(null);
	useEffect(() => {
		let alive = true;
		invoke<{ present: boolean }>("get_battery_details")
			.then((details) => {
				if (alive) setPresent(details.present);
			})
			.catch(() => {});
		return () => {
			alive = false;
		};
	}, []);
	return present;
}
