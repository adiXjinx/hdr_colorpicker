export type Vec3f = { r: number; g: number; b: number };
export type Vec3u8 = { r: number; g: number; b: number };

export type Position = { x: number; y: number };

export type SamplePayload = {
  position: Position;
  hdrLinear: Vec3f;
  toneMappedLinear: Vec3f;
  traditionalSrgb8bit: Vec3u8;
  traditionalHex: string;
  traditionalCssRgb: string;
  traditionalCssHsl: string;
  srgb8bit: Vec3u8;
  hex: string;
  cssRgb: string;
  cssHsl: string;
  tailwindText: string;
  tailwindBg: string;
  deltaNote?: string;
};

export type CalibrationSettings = {
  luminanceScale: number;
  step: number;
};

export type CopyFormat =
  | "Hex"
  | "CssRgb"
  | "CssHsl"
  | "TailwindText"
  | "TailwindBg"
  | "All";

export const DEFAULT_CALIBRATION: CalibrationSettings = {
  luminanceScale: 1,
  step: 0.05,
};
