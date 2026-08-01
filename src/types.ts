export type Alignment = "left" | "center" | "right";
export type ExportFormat = "mov" | "webm";
export type ExportBackground = "transparent" | "black" | "green" | "custom";
export type PreviewBackground = "dark" | "black" | "white" | "checkerboard" | "custom";
export type TranslationLayout = "original" | "original-translation" | "translation-original" | "translation";

export interface Cue {
  id: string;
  startMs: number;
  endMs: number;
  lines: string[];
  translationLines: string[];
}

export interface Project {
  version: number;
  name: string;
  canvas: { width: number; height: number; frameRate: number; durationMs: number };
  audioPath?: string | null;
  cues: Cue[];
  lyricStyle: {
    fontFamily: string;
    fontPath?: string | null;
    fontSize: number;
    activeColor: string;
    inactiveColor: string;
    strokeColor: string;
    strokeWidth: number;
    shadowColor: string;
    shadowOffset: number;
    lineGap: number;
    alignment: Alignment;
    focusPosition: number;
    inactiveOpacity: number;
    activeScale: number;
    transitionMs: number;
  };
  exportSettings: {
    format: ExportFormat;
    includeAudio: boolean;
    outputPath?: string | null;
    background: ExportBackground;
    backgroundColor: string;
  };
  translationSettings: {
    sourceLanguage: string;
    targetLanguage: string;
    layout: TranslationLayout;
  };
  previewBackground: PreviewBackground;
  previewCustomColor: string;
}

export interface RenderItem {
  cueId: string;
  text: string;
  x: number;
  y: number;
  opacity: number;
  scale: number;
  active: boolean;
}

export interface RenderFrame {
  timestampMs: number;
  activeGroupId?: string | null;
  items: RenderItem[];
}

export interface AudioInfo { path: string; durationMs: number }
export interface ModelStatus { installed: boolean; path: string; name: string }
export interface TaskEvent {
  taskId: string;
  status: "running" | "complete" | "error";
  message: string;
  progress: number;
  outputPath?: string | null;
}
