import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { markDefault, type AudioOutput } from "../audioOutputs";

/** The computer's audio outputs while `active`: read when it turns on, then kept
 * current with `audio-outputs-changed`. Reading enumerates every endpoint, so
 * nothing is read while the picker is closed. */
export function useAudioOutputs(active: boolean) {
	const [outputs, setOutputs] = useState<AudioOutput[]>([]);
	const outputsRef = useRef(outputs);
	outputsRef.current = outputs;

	const refresh = useCallback(() => {
		invoke<AudioOutput[]>("list_audio_outputs")
			.then(setOutputs)
			.catch(() => {});
	}, []);

	useEffect(() => {
		if (!active) return;
		refresh();
		const unlisten = listen("audio-outputs-changed", refresh);
		return () => {
			unlisten.then((f) => f());
		};
	}, [active, refresh]);

	/** Marks the pick at once; if Windows refuses it, re-reads the list. */
	const select = useCallback(async (id: string) => {
		const before = outputsRef.current;
		setOutputs(markDefault(before, id));
		try {
			await invoke("set_default_audio_output", { id });
			return true;
		} catch {
			// Put the old mark back, then read again: a refused pick usually means a
			// device just went away, and `before` may already be out of date.
			setOutputs(before);
			refresh();
			return false;
		}
	}, [refresh]);

	return { outputs, select, refresh };
}
