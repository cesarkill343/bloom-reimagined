import { useEffect, useRef, useState } from "react";
import { motion } from "framer-motion";
import { invoke } from "@tauri-apps/api/core";
import { Monitor } from "lucide-react";
import { useTranslation } from "../i18n";

const SPRING = { type: "spring" as const, stiffness: 400, damping: 25 };

function sendRect(rect: { x: number; y: number; width: number; height: number } | null) {
	invoke("update_desktop_corner_rect", { rect }).catch(() => {});
}

/**
 * The "show desktop" sliver in the screen's bottom-right corner, which Windows
 * keeps on its own taskbar. It rests as a thin bar flush with the corner and
 * springs open under the pointer. The window is click-through except over the
 * rect reported here (see desktop_corner.rs).
 */
export function DesktopCornerButton({ scale }: { scale: number }) {
	const { t } = useTranslation();
	const ref = useRef<HTMLButtonElement>(null);
	const [hovered, setHovered] = useState(false);

	const measure = () => {
		const r = ref.current?.getBoundingClientRect();
		if (!r) return;
		sendRect({
			x: Math.floor(r.x),
			y: Math.floor(r.y),
			width: Math.ceil(r.width),
			height: Math.ceil(r.height)
		});
	};
	const measureRef = useRef(measure);
	measureRef.current = measure;

	// Cleared only when the button really goes away, never between updates.
	useEffect(() => {
		const onResize = () => measureRef.current();
		window.addEventListener("resize", onResize);
		return () => {
			window.removeEventListener("resize", onResize);
			sendRect(null);
		};
	}, []);

	const rest = { width: 4 * scale, height: 36 * scale };
	const open = { width: 44 * scale, height: 44 * scale };

	// Opening claims the whole open size at once, so the pointer never falls
	// out of the clickable area while the spring is still growing. Closing
	// reports the smaller size once the spring has settled (onAnimationComplete).
	useEffect(() => {
		if (hovered) {
			sendRect({
				x: Math.floor(window.innerWidth - open.width),
				y: Math.floor(window.innerHeight - open.height),
				width: Math.ceil(open.width),
				height: Math.ceil(open.height)
			});
		} else {
			measureRef.current();
		}
	}, [hovered, scale]);

	const size = hovered ? open : rest;

	return (
		<motion.button
			ref={ref}
			className={`desktop-corner-btn ${hovered ? "is-open" : ""}`}
			aria-label={t("ui.dock.showDesktop")}
			title={t("ui.dock.showDesktop")}
			initial={false}
			animate={{
				...size,
				opacity: hovered ? 1 : 0.35,
				borderTopLeftRadius: hovered ? 14 * scale : 4 * scale
			}}
			transition={SPRING}
			whileTap={{ scale: 0.92 }}
			onAnimationComplete={() => measureRef.current()}
			onMouseEnter={() => setHovered(true)}
			onMouseLeave={() => setHovered(false)}
			onClick={(e) => {
				e.stopPropagation();
				invoke("toggle_desktop").catch(() => {});
			}}
		>
			<motion.span
				className="desktop-corner-icon"
				initial={false}
				animate={{ opacity: hovered ? 1 : 0, scale: hovered ? 1 : 0.5 }}
				transition={SPRING}
			>
				<Monitor size={18 * scale} strokeWidth={1.75} />
			</motion.span>
		</motion.button>
	);
}
