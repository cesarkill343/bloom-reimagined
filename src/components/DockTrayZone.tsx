import { forwardRef, useEffect, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { invoke } from "@tauri-apps/api/core";
import { ChevronUp } from "lucide-react";
import type { TrayApp } from "../dockApps";
import { useTranslation } from "../i18n";

// Icons by executable path, shared across renders: tray apps rarely change.
const iconCache = new Map<string, string | null>();

function TrayIcon({ app }: { app: TrayApp }) {
	const [icon, setIcon] = useState<string | null | undefined>(() => iconCache.get(app.path));
	useEffect(() => {
		if (iconCache.has(app.path)) return;
		let alive = true;
		invoke<string | null>("get_app_icon", { path: app.path, name: app.name || null, hwnd: null })
			.catch(() => null)
			.then((result) => {
				iconCache.set(app.path, result);
				if (alive) setIcon(result);
			});
		return () => {
			alive = false;
		};
	}, [app.path, app.name]);

	return icon ? (
		<img className="dock-tray-icon-img" src={icon} alt="" draggable={false} />
	) : (
		<span className="dock-tray-icon-img dock-tray-fallback">
			{app.name.slice(0, 1).toUpperCase()}
		</span>
	);
}

/**
 * The dock's tray: one button at the end of the dock that opens a menu of the
 * apps Windows shows in its notification area. A click on an app does what a
 * click on its tray icon does; a right-click opens the app's own tray menu.
 * The menu's box is reported by the dock (set_menu_open) so it takes clicks.
 */
export const DockTrayZone = forwardRef<
	HTMLDivElement,
	{
		apps: TrayApp[];
		open: boolean;
		onToggle: () => void;
		onActivate: (app: TrayApp) => void;
		onMenu: (trayId: string) => void;
	}
>(function DockTrayZone({ apps, open, onToggle, onActivate, onMenu }, menuRef) {
	const { t } = useTranslation();
	return (
		<div className="dock-tray-zone">
			<motion.button
				className={`dock-tray-toggle ${open ? "is-open" : ""}`}
				aria-label={t("ui.dock.trayApps")}
				aria-expanded={open}
				title={t("ui.dock.trayApps")}
				whileTap={{ scale: 0.9 }}
				onClick={(e) => {
					e.stopPropagation();
					onToggle();
				}}
			>
				<motion.span
					animate={{ rotate: open ? 180 : 0 }}
					transition={{ type: "spring", stiffness: 400, damping: 25 }}
					style={{ display: "flex" }}
				>
					<ChevronUp size={16} strokeWidth={2.25} />
				</motion.span>
			</motion.button>
			<AnimatePresence>
				{open && (
					<motion.div
						ref={menuRef}
						className="dock-tray-menu"
						role="menu"
						initial={{ opacity: 0, y: 8, scale: 0.96 }}
						animate={{ opacity: 1, y: 0, scale: 1 }}
						exit={{ opacity: 0, y: 8, scale: 0.96 }}
						transition={{ type: "spring", stiffness: 420, damping: 30 }}
						onClick={(e) => e.stopPropagation()}
					>
						<span className="dock-tray-menu-title">{t("ui.dock.trayApps")}</span>
						{apps.map((app) => (
							<button
								key={app.path}
								className="dock-tray-row"
								role="menuitem"
								onClick={() => onActivate(app)}
								onContextMenu={(e) => {
									e.preventDefault();
									onMenu(app.tray_ids[0]);
								}}
							>
								<TrayIcon app={app} />
								<span className="dock-tray-name">{app.name}</span>
							</button>
						))}
					</motion.div>
				)}
			</AnimatePresence>
		</div>
	);
});
