import { motion } from "framer-motion";
import { PauseIcon, PlayIcon } from "../icons";
import { useTranslation } from "../i18n";
import { SongTicker } from "./SongTicker";
import "./NowPlayingStrip.css";

/**
 * The song playing, as a slim strip at the top of the open Calendar and
 * Command Center. A tap opens the full player; the button plays or pauses.
 */
export function NowPlayingStrip({
	title,
	artist,
	artUrl,
	isPlaying,
	onTogglePlay,
	onOpenPlayer
}: {
	title: string;
	artist: string;
	artUrl: string | null;
	isPlaying: boolean;
	onTogglePlay: () => void;
	onOpenPlayer: () => void;
}) {
	const { t } = useTranslation();
	return (
		<motion.div
			className="now-playing-strip"
			initial={{ opacity: 0, y: -4 }}
			animate={{ opacity: 1, y: 0 }}
			exit={{ opacity: 0, y: -4 }}
			transition={{ type: "spring", stiffness: 400, damping: 30 }}
			onClick={(e) => {
				e.stopPropagation();
				onOpenPlayer();
			}}
			title={t("notch.music.openPlayer")}
		>
			{artUrl ? (
				<img className="now-playing-strip-art" src={artUrl} alt="" draggable={false} />
			) : (
				<span className="now-playing-strip-art is-empty" />
			)}
			<div className="now-playing-strip-text">
				<SongTicker key={`${title}|${artist}`} title={`${title} — ${artist}`}>
					<span className="now-playing-title">{title}</span>
					{artist && <span className="now-playing-artist"> — {artist}</span>}
				</SongTicker>
			</div>
			<motion.button
				className="now-playing-strip-btn"
				whileTap={{ scale: 0.88 }}
				aria-label={isPlaying ? t("notch.music.pause") : t("notch.music.play")}
				title={isPlaying ? t("notch.music.pause") : t("notch.music.play")}
				onClick={(e) => {
					e.stopPropagation();
					onTogglePlay();
				}}
			>
				{isPlaying ? <PauseIcon size={14} /> : <PlayIcon size={14} />}
			</motion.button>
		</motion.div>
	);
}
