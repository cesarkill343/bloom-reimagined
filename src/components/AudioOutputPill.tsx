import { HeadphonesIcon } from "../icons";
import { useTranslation } from "../i18n";
import { useAudioOutputs } from "../hooks/useAudioOutputs";

/**
 * The Command Center tile for the audio output: shows the current output and
 * opens the picker. Mounted only while the Command Center is on screen, so the
 * endpoints are read then and not on every notch expansion.
 */
export function AudioOutputPill({ onOpen }: { onOpen: () => void }) {
	const { t } = useTranslation();
	const { outputs } = useAudioOutputs(true);
	const current = outputs.find((o) => o.isDefault);

	return (
		<div
			className="cc-pill-tile active"
			onClick={(e) => {
				e.stopPropagation();
				onOpen();
			}}
			title={t("notch.music.audioOutput")}
		>
			<div className="cc-pill-icon-wrapper">
				<HeadphonesIcon size={16} />
			</div>
			<div className="cc-pill-info">
				<span className="cc-pill-title">{t("notch.audioOutput.title")}</span>
				<span className="cc-pill-status">{current?.name ?? t("notch.audioOutput.empty")}</span>
			</div>
		</div>
	);
}
