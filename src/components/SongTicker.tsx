import { useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { TICKER_GAP, tickerDuration } from "../songTicker";
import "./SongTicker.css";

/**
 * Text in a fixed-width slot that, when it doesn't fit, runs right to left
 * without end, like a shop's LED sign: a copy follows it in, so the loop has
 * no jump. Text that fits stays still and centered. Give it a `key` that
 * changes with the text, so a new song starts from the left.
 */
export function SongTicker({ children, title }: { children: ReactNode; title?: string }) {
	const boxRef = useRef<HTMLDivElement>(null);
	const textRef = useRef<HTMLSpanElement>(null);
	const [textWidth, setTextWidth] = useState(0);
	const [overflows, setOverflows] = useState(false);

	useLayoutEffect(() => {
		const check = () => {
			const box = boxRef.current;
			const text = textRef.current;
			if (!box || !text) return;
			const width = text.offsetWidth;
			setTextWidth(width);
			setOverflows(width > box.clientWidth + 1);
		};
		check();
		const observer = new ResizeObserver(check);
		if (boxRef.current) observer.observe(boxRef.current);
		if (textRef.current) observer.observe(textRef.current);
		return () => observer.disconnect();
	}, []);

	return (
		<div ref={boxRef} className={`song-ticker ${overflows ? "is-running" : ""}`} title={title}>
			<div
				className="song-ticker-track"
				style={
					overflows
						? ({
								"--ticker-shift": `${textWidth + TICKER_GAP}px`,
								"--ticker-duration": `${tickerDuration(textWidth)}s`,
								gap: `${TICKER_GAP}px`
							} as React.CSSProperties)
						: undefined
				}
			>
				<span ref={textRef} className="song-ticker-text">
					{children}
				</span>
				{overflows && (
					<span className="song-ticker-text" aria-hidden="true">
						{children}
					</span>
				)}
			</div>
		</div>
	);
}
