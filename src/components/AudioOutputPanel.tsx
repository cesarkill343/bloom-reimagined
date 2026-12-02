import { AnimatePresence, motion } from "framer-motion";
import { invoke } from "@tauri-apps/api/core";
import { Check, Headset, Monitor, AudioLines } from "lucide-react";
import { HeadphonesIcon, SpeakerIcon } from "../icons";
import { useTranslation } from "../i18n";
import { useAudioOutputs } from "../hooks/useAudioOutputs";
import { batteryFor, shortOutputName, type AudioOutput } from "../audioOutputs";
import { useConnectedDevices } from "../hooks/useConnectedDevices";
import { VolumeHighIcon, VolumeLowIcon } from "../icons";
import "./AudioOutputPanel.css";

const SPRING = { type: "spring" as const, stiffness: 400, damping: 30, mass: 0.8 };

function FormIcon({ form }: { form: AudioOutput["form"] }) {
	switch (form) {
		case "speakers":
			return <SpeakerIcon size={16} />;
		case "headphones":
			return <HeadphonesIcon size={16} />;
		case "headset":
			return <Headset size={16} strokeWidth={1.75} />;
		case "display":
			return <Monitor size={16} strokeWidth={1.75} />;
		default:
			return <AudioLines size={16} strokeWidth={1.75} />;
	}
}

/**
 * A sheet over the open notch listing the computer's audio outputs. Picking
 * one makes it Windows' default for every app.
 */
export function AudioOutputPanel({
	open,
	onClose,
	volume,
	onVolumeChange
}: {
	open: boolean;
	onClose: () => void;
	volume: number;
	onVolumeChange: (volume: number) => void;
}) {
	const { t } = useTranslation();
	const { outputs, select } = useAudioOutputs(open);
	const { devices } = useConnectedDevices(open);

	return (
		<AnimatePresence>
			{open && (
				<motion.div
					key="audio-output-panel"
					className="audio-output-panel"
					initial={{ opacity: 0, y: -8, scale: 0.97 }}
					animate={{ opacity: 1, y: 0, scale: 1 }}
					exit={{ opacity: 0, y: -8, scale: 0.97 }}
					transition={SPRING}
					onClick={(e) => {
						e.stopPropagation();
						onClose();
					}}
					onWheel={(e) => e.stopPropagation()}
				>
					<div
						className="audio-output-list"
						role="listbox"
						aria-label={t("notch.audioOutput.title")}
					>
						<span className="audio-output-title">{t("notch.audioOutput.title")}</span>
						<div className="audio-output-volume" onClick={(e) => e.stopPropagation()}>
							<VolumeLowIcon size={12} style={{ opacity: 0.6 }} />
							<input
								type="range"
								min="0"
								max="1"
								step="0.01"
								value={volume}
								aria-label={t("notch.music.volume")}
								style={{ "--fill": `${volume * 100}%` } as React.CSSProperties}
								onChange={(e) => onVolumeChange(parseFloat(e.target.value))}
								onPointerDown={(e) => e.stopPropagation()}
							/>
							<VolumeHighIcon size={12} style={{ opacity: 0.6 }} />
							<span className="audio-output-volume-value">{Math.round(volume * 100)}%</span>
						</div>
						{outputs.length === 0 && (
							<span className="audio-output-empty">{t("notch.audioOutput.empty")}</span>
						)}
						{outputs.map((o, i) => (
							<motion.button
								key={o.id}
								role="option"
								aria-selected={o.isDefault}
								className={`audio-output-row ${o.isDefault ? "is-default" : ""}`}
								initial={{ opacity: 0, y: -4 }}
								animate={{ opacity: 1, y: 0 }}
								transition={{ ...SPRING, delay: i * 0.03 }}
								whileTap={{ scale: 0.97 }}
								onClick={async (e) => {
									e.stopPropagation();
									if (o.isDefault) return onClose();
									if (await select(o.id)) onClose();
								}}
							>
								<span className="audio-output-icon">
									<FormIcon form={o.form} />
								</span>
								<span className="audio-output-name" title={o.name}>
									{shortOutputName(o.name)}
								</span>
								{batteryFor(o.name, devices) !== null && (
									<span className="audio-output-battery">{batteryFor(o.name, devices)}%</span>
								)}
								{o.isDefault && (
									<Check size={14} strokeWidth={2.25} className="audio-output-check" />
								)}
							</motion.button>
						))}
						<button
							className="audio-output-more"
							onClick={(e) => {
								e.stopPropagation();
								invoke("open_sound_settings").catch(() => {});
								onClose();
							}}
						>
							{t("notch.audioOutput.moreSettings")}
						</button>
					</div>
				</motion.div>
			)}
		</AnimatePresence>
	);
}
