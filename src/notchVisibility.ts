export interface NotchVisibilityState {
	/** Onboarding reveal or the startup animation is running. */
	revealing: boolean;
	/** An agent alert is active or still on screen. */
	agentAlertShowing: boolean;
	deviceAlertOnScreen: boolean;
	notchMode: string;
	isOverlapped: boolean;
	/** The pointer is on the notch or its edge, or just left (grace). */
	interacting: boolean;
	/** A brief event peek (new track, attention) is on. */
	eventPeek: boolean;
}

/**
 * Whether the notch hides. In peek mode an agent alert waits for the pointer
 * like everything else; only event peeks and device alerts show it on their
 * own. In smart mode an agent alert still keeps it out from under windows.
 */
export function isNotchHidden(s: NotchVisibilityState): boolean {
	if (s.revealing || s.deviceAlertOnScreen) return false;
	if (s.notchMode === "peek") return !s.interacting && !s.eventPeek;
	if (s.agentAlertShowing) return false;
	return s.notchMode === "smart" && s.isOverlapped && !s.interacting;
}
