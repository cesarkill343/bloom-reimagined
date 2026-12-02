/** Panels remembered for the notch's back button; older ones fall off. */
export const PANEL_HISTORY_LIMIT = 10;

/** The history after moving from one open panel to another. */
export function recordMove<T>(history: T[], from: T, to: T): T[] {
	if (from === to) return history;
	return [...history, from].slice(-PANEL_HISTORY_LIMIT);
}

/** The panel the back button returns to, and the history left after it. */
export function goBack<T>(history: T[]): { target: T | null; history: T[] } {
	if (history.length === 0) return { target: null, history: [] };
	return { target: history[history.length - 1], history: history.slice(0, -1) };
}
