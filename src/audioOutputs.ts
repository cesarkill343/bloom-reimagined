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
