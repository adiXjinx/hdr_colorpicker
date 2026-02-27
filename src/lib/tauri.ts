import type { UnlistenFn } from "@tauri-apps/api/event";
import type { CalibrationSettings, CopyFormat, SamplePayload } from "@/lib/types";

const hasWindow = typeof window !== "undefined";

export const isTauri = () => hasWindow && "__TAURI_INTERNALS__" in window;

async function invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (!isTauri()) {
    throw new Error("Tauri runtime not available");
  }

  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<T>(command, args);
}

export async function startPicker(): Promise<void> {
  return invoke("start_picker");
}

export async function cancelPicker(): Promise<void> {
  return invoke("cancel_picker");
}

export async function getCurrentSample(x: number, y: number): Promise<SamplePayload> {
  return invoke("get_current_sample", { x, y });
}

export async function copySample(format: CopyFormat): Promise<void> {
  return invoke("copy_sample", { format });
}

export async function getCalibration(): Promise<CalibrationSettings> {
  return invoke("get_calibration");
}

export async function setCalibration(calibration: CalibrationSettings): Promise<CalibrationSettings> {
  return invoke("set_calibration", { calibration });
}

export async function markFrontendReady(): Promise<void> {
  return invoke("mark_frontend_ready");
}

export async function onEvent<T>(name: string, handler: (payload: T) => void): Promise<UnlistenFn> {
  if (!isTauri()) {
    return () => {};
  }
  const { listen } = await import("@tauri-apps/api/event");
  return listen<T>(name, (event) => handler(event.payload));
}
