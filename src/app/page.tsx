"use client";

import { useCallback, useEffect, useMemo, useState } from "react";

import {
  cancelPicker,
  copySample,
  getCalibration,
  getCurrentSample,
  isTauri,
  markFrontendReady,
  onEvent,
  setCalibration,
  startPicker,
} from "@/lib/tauri";
import {
  DEFAULT_CALIBRATION,
  type CalibrationSettings,
  type CopyFormat,
  type SamplePayload,
} from "@/lib/types";

type Cursor = { x: number; y: number };

const QUICK_COPY: Array<{ key: string; format: CopyFormat; label: string }> = [
  { key: "1", format: "Hex", label: "Hex" },
  { key: "2", format: "CssRgb", label: "rgb()" },
  { key: "3", format: "CssHsl", label: "hsl()" },
  { key: "4", format: "TailwindText", label: "tailwind text" },
  { key: "5", format: "TailwindBg", label: "tailwind bg" },
];

export default function Home() {
  const runningInTauri = isTauri();
  const [active, setActive] = useState(false);
  const [freeMouse, setFreeMouse] = useState(false);
  const [cursor, setCursor] = useState<Cursor>({ x: 0, y: 0 });
  const [sample, setSample] = useState<SamplePayload | null>(null);
  const [copyFormat, setCopyFormat] = useState<CopyFormat>("Hex");
  const [calibration, setCalibrationState] = useState<CalibrationSettings>(DEFAULT_CALIBRATION);
  const [error, setError] = useState<string | null>(
    runningInTauri ? null : "Run this UI via Tauri to enable capture and clipboard commands.",
  );

  useEffect(() => {
    if (!runningInTauri) {
      return;
    }

    let unlisten: Array<() => void> = [];
    (async () => {
      await markFrontendReady().catch(() => undefined);
      const saved = await getCalibration().catch(() => DEFAULT_CALIBRATION);
      setCalibrationState(saved);

      unlisten = [
        await onEvent("picker://hotkey", async () => {
          try {
            await startPicker();
            setActive(true);
            setFreeMouse(false);
            setError(null);
          } catch (e) {
            setError((e as Error).message);
          }
        }),
        await onEvent("picker://deactivated", () => {
          setActive(false);
          setFreeMouse(false);
          setSample(null);
        }),
        await onEvent<{ message: string }>("picker://error", (payload) => {
          setError(payload.message);
        }),
      ];
    })();

    return () => {
      for (const unsub of unlisten) {
        unsub();
      }
    };
  }, [runningInTauri]);

  const refreshSample = useCallback(
    async (x: number, y: number) => {
      if (!active || !runningInTauri) {
        return;
      }
      try {
        const current = await getCurrentSample(x, y);
        setSample(current);
      } catch (e) {
        setError((e as Error).message);
      }
    },
    [active, runningInTauri],
  );

  useEffect(() => {
    const onMove = (event: MouseEvent) => {
      if (freeMouse) return;
      const next = { x: event.clientX, y: event.clientY };
      setCursor(next);
      void refreshSample(next.x, next.y);
    };

    const onClick = (event: MouseEvent) => {
      if (!active || event.button !== 0) return;
      const target = event.target as Element | null;
      if (target?.closest(".magnifier")) {
        return;
      }
      void copySample(copyFormat);
    };
    const onContextMenu = (event: MouseEvent) => {
      event.preventDefault();
      if (active) {
        void cancelPicker();
      }
    };

    const onKeyDown = (event: KeyboardEvent) => {
      if (!active) return;
      if (event.key === "Alt" && !event.repeat) {
        setFreeMouse((prev) => !prev);
        return;
      }
      if (event.key === "Escape") {
        void cancelPicker();
        return;
      }
      if (event.key === "Enter") {
        void copySample(copyFormat);
        return;
      }
      const quick = QUICK_COPY.find((entry) => entry.key === event.key);
      if (quick) {
        setCopyFormat(quick.format);
        void copySample(quick.format);
      }
    };

    window.addEventListener("mousemove", onMove);
    window.addEventListener("click", onClick);
    window.addEventListener("contextmenu", onContextMenu);
    window.addEventListener("keydown", onKeyDown);

    return () => {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("click", onClick);
      window.removeEventListener("contextmenu", onContextMenu);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [active, copyFormat, freeMouse, refreshSample]);

  const magnifierStyle = useMemo(() => {
    const offset = 26;
    const width = 320;
    const height = 260;
    const viewportWidth = typeof window === "undefined" ? 1920 : window.innerWidth;
    const viewportHeight = typeof window === "undefined" ? 1080 : window.innerHeight;
    const onRightEdge = cursor.x + width + offset > viewportWidth;
    const onBottomEdge = cursor.y + height + offset > viewportHeight;

    return {
      left: onRightEdge ? cursor.x - width - offset : cursor.x + offset,
      top: onBottomEdge ? cursor.y - height - offset : cursor.y + offset,
    };
  }, [cursor]);

  const calibrationLabel = calibration.luminanceScale.toFixed(2);

  const applyCalibration = async (next: number) => {
    setCalibrationState((prev) => ({ ...prev, luminanceScale: next }));
    const saved = await setCalibration({
      ...calibration,
      luminanceScale: next,
    }).catch(() => null);
    if (saved) {
      setCalibrationState(saved);
      if (active) {
        void refreshSample(cursor.x, cursor.y);
      }
    }
  };

  return (
    <main className={`overlay ${active ? "active" : "idle"}`}>
      <div className="crosshair" style={{ left: cursor.x, top: cursor.y }} />

      <section className="magnifier" style={magnifierStyle} aria-live="polite">
        <header>
          <p className="app-title">Jinx-Vision</p>
          <p className="app-subtitle">Alt+Shift+P to freeze current frame</p>
          {active ? (
            <p className={`mode-chip ${freeMouse ? "on" : "off"}`}>
              Alt toggle: {freeMouse ? "Free Mouse ON" : "Tracking ON"}
            </p>
          ) : null}
          {!active && runningInTauri ? (
            <button
              className="start-button"
              onClick={() => {
                void startPicker().then(() => {
                  setActive(true);
                  setFreeMouse(false);
                });
              }}
            >
              Start picker
            </button>
          ) : null}
        </header>

        <section className="comparison">
          <article className="compare-card">
            <h3>HDR Source</h3>
            <div className="compare-row">
              <span>scRGB (linear)</span>
              <strong>
                {sample
                  ? `${sample.hdrLinear.r.toFixed(3)}, ${sample.hdrLinear.g.toFixed(3)}, ${sample.hdrLinear.b.toFixed(3)}`
                  : "-"}
              </strong>
            </div>
            <div className="compare-row">
              <span>Tone mapped</span>
              <strong>
                {sample
                  ? `${sample.toneMappedLinear.r.toFixed(3)}, ${sample.toneMappedLinear.g.toFixed(3)}, ${sample.toneMappedLinear.b.toFixed(3)}`
                  : "-"}
              </strong>
            </div>
            <div className="compare-row">
              <span>Hex (traditional picker)</span>
              <strong>{sample?.traditionalHex ?? "-"}</strong>
            </div>
            <div className="compare-row">
              <span>rgb() (traditional picker)</span>
              <strong>{sample?.traditionalCssRgb ?? "-"}</strong>
            </div>
            <div className="compare-row">
              <span>hsl() (traditional picker)</span>
              <strong>{sample?.traditionalCssHsl ?? "-"}</strong>
            </div>
            <div className="swatch-wrap">
              <span>Preview</span>
              <div
                className="swatch"
                style={{
                  background: sample ? sample.traditionalHex : "#2B2F36",
                }}
              />
            </div>
          </article>

          <article className="compare-card">
            <h3>SDR Output</h3>
            <div className="compare-row">
              <span>Hex</span>
              <strong>{sample?.hex ?? "-"}</strong>
            </div>
            <div className="compare-row">
              <span>rgb()</span>
              <strong>{sample?.cssRgb ?? "-"}</strong>
            </div>
            <div className="compare-row">
              <span>hsl()</span>
              <strong>{sample?.cssHsl ?? "-"}</strong>
            </div>
            <div className="compare-row">
              <span>8-bit</span>
              <strong>
                {sample
                  ? `${sample.srgb8bit.r}, ${sample.srgb8bit.g}, ${sample.srgb8bit.b}`
                  : "-"}
              </strong>
            </div>
            <div className="swatch-wrap">
              <span>Final color</span>
              <div
                className="swatch"
                style={{
                  background: sample ? sample.hex : "#111417",
                }}
              />
            </div>
          </article>
        </section>

        <div className="controls">
          <label htmlFor="luminance">SDR compensation {calibrationLabel}x</label>
          <input
            id="luminance"
            type="range"
            min={0.5}
            max={2.0}
            step={calibration.step}
            value={calibration.luminanceScale}
            onChange={(event) => void applyCalibration(Number(event.target.value))}
          />
          <div className="buttons">
            {QUICK_COPY.map((item) => (
              <button
                key={item.format}
                className={copyFormat === item.format ? "selected" : ""}
                onClick={() => {
                  setCopyFormat(item.format);
                  void copySample(item.format);
                }}
              >
                {item.key}. {item.label}
              </button>
            ))}
            <button onClick={() => void copySample("All")}>Copy all</button>
            <button
              onClick={() => {
                void cancelPicker();
                setActive(false);
              }}
            >
              Cancel (Esc)
            </button>
          </div>
        </div>

        {sample?.deltaNote ? <p className="status">Note: {sample.deltaNote}</p> : null}
        {error ? <p className="error">{error}</p> : null}
      </section>
    </main>
  );
}
