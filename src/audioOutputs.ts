/** An audio output as `list_audio_outputs` returns it. */
export interface AudioOutput {
	id: string;
	name: string;
	form: "speakers" | "headphones" | "headset" | "display" | "other";
	isDefault: boolean;
}

/** A copy of the list with only `id` marked as the default. */
export function markDefault(list: AudioOutput[], id: string): AudioOutput[] {
	return list.map((o) => ({ ...o, isDefault: o.id === id }));
}

// Words Windows' audio drivers add that say nothing about which device it is.
const NAME_NOISE =
	/\(R\)|\(TM\)|®|™|\b(?:High Definition|Audio|Stereo|Hands-Free|Hands Free|Device)\b/gi;

/**
 * A shorter label for an output: "Altavoces (Realtek(R) Audio)" reads as
 * "Altavoces · Realtek". The part in brackets keeps only what tells devices
 * apart, and is dropped when nothing is left of it.
 */
export function shortOutputName(name: string): string {
	const match = /^(.*?)\s*\((.*)\)\s*$/.exec(name.trim());
	if (!match) return name.trim();
	const base = match[1].trim();
	const inner = match[2]
		.replace(NAME_NOISE, " ")
		.replace(/^\s*\d+\s*-\s*/, "")
		.replace(/\s+/g, " ")
		.trim();
	if (!base) return inner;
	if (!inner || base.toLowerCase().includes(inner.toLowerCase())) return base;
	return `${base} · ${inner}`;
}

/** The battery of the connected Bluetooth device an output is named after. */
export function batteryFor(
	outputName: string,
	devices: { name: string; connected: boolean; battery: number | null }[] | null
): number | null {
	if (!devices) return null;
	const lower = outputName.toLowerCase();
	const device = devices.find(
		(d) =>
			d.connected &&
			d.battery !== null &&
			d.name.trim() !== "" &&
			lower.includes(d.name.toLowerCase())
	);
	return device?.battery ?? null;
}
