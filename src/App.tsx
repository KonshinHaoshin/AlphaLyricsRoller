import { useEffect, useMemo, useRef, useState } from "react";
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open, save } from "@tauri-apps/plugin-dialog";
import {
  AlignCenter, AlignLeft, AlignRight, Captions, ChevronDown, Download, Eraser, FileAudio,
  FileText, FolderOpen, Languages, LoaderCircle, Music2, Pause, Play, Plus, RotateCcw,
  Save, Scissors, Settings2, Trash2, Upload
} from "lucide-react";
import { formatTime, parseTime } from "./lib/time";
import type { AudioInfo, Cue, ExportBackground, ModelStatus, Project, PreviewBackground, RenderFrame, RenderItem, TaskEvent, TranslationLayout } from "./types";

const newCue = (startMs = 0): Cue => ({
  id: crypto.randomUUID(), startMs, endMs: startMs + 2800, lines: ["新歌词"], translationLines: []
});

function displayLines(cue: Cue, layout: TranslationLayout): string[] {
  const original = cue.lines.filter((line) => line.trim().length > 0);
  const translation = cue.translationLines.filter((line) => line.trim().length > 0);
  if (!translation.length) return original;
  if (layout === "original") return original;
  if (layout === "translation") return translation;
  return layout === "translation-original"
    ? [...translation, ...original]
    : [...original, ...translation];
}

function buildPreviewFrame(project: Project, timestampMs: number): RenderFrame {
  const grouped = new Map<number, Cue[]>();
  for (const cue of project.cues) {
    const group = grouped.get(cue.startMs) ?? [];
    group.push(cue);
    grouped.set(cue.startMs, group);
  }
  const groups = [...grouped.entries()].sort(([left], [right]) => left - right).map(([startMs, cues]) => ({
    id: cues[0].id,
    startMs,
    endMs: Math.max(...cues.map((cue) => cue.endMs)),
    lines: cues.flatMap((cue) => displayLines(cue, project.translationSettings.layout))
  }));
  if (!groups.length) return { timestampMs, activeGroupId: null, items: [] };

  let activeIndex = 0;
  groups.forEach((group, index) => { if (group.startMs <= timestampMs) activeIndex = index; });
  const rowHeight = project.lyricStyle.fontSize * 1.3 + project.lyricStyle.lineGap;
  const focusY = project.canvas.height * project.lyricStyle.focusPosition;
  const gap = Math.max(rowHeight * .32, 18);
  const heights = groups.map((group) => group.lines.length * rowHeight);
  const centers = groups.map(() => focusY);
  for (let index = activeIndex - 1; index >= 0; index -= 1) {
    centers[index] = centers[index + 1] - (heights[index] + heights[index + 1]) / 2 - gap;
  }
  for (let index = activeIndex + 1; index < groups.length; index += 1) {
    centers[index] = centers[index - 1] + (heights[index - 1] + heights[index]) / 2 + gap;
  }
  const previousCenters = groups.map(() => focusY);
  if (activeIndex > 0) {
    const previousIndex = activeIndex - 1;
    previousCenters[previousIndex] = focusY;
    for (let index = previousIndex - 1; index >= 0; index -= 1) {
      previousCenters[index] = previousCenters[index + 1] - (heights[index] + heights[index + 1]) / 2 - gap;
    }
    for (let index = previousIndex + 1; index < groups.length; index += 1) {
      previousCenters[index] = previousCenters[index - 1] + (heights[index - 1] + heights[index]) / 2 + gap;
    }
  }
  const transitionMs = Math.max(0, project.lyricStyle.transitionMs);
  const elapsed = timestampMs - groups[activeIndex].startMs;
  const transitionProgress = activeIndex > 0 && elapsed < transitionMs
    ? Math.max(0, Math.min(1, elapsed / Math.max(1, transitionMs)))
    : 1;
  const displayCenters = centers.map((center, index) => previousCenters[index] + (center - previousCenters[index]) * transitionProgress);
  const x = project.lyricStyle.alignment === "left" ? project.canvas.width * .1
    : project.lyricStyle.alignment === "right" ? project.canvas.width * .9 : project.canvas.width / 2;
  const items: RenderItem[] = [];
  groups.forEach((group, groupIndex) => {
    const groupHeight = group.lines.length * rowHeight;
    const baseY = displayCenters[groupIndex] - groupHeight / 2;
    const active = groupIndex === activeIndex && timestampMs >= group.startMs && timestampMs < group.endMs;
    const edge = Math.max(0, Math.min(1, baseY / project.canvas.height));
    const edgeFade = Math.max(0, Math.min(1, Math.min(edge, 1 - edge) * 4));
    const opacity = active ? 1 : project.lyricStyle.inactiveOpacity * edgeFade;
    group.lines.forEach((text, lineIndex) => items.push({
      cueId: group.id,
      text,
      x,
      y: baseY + lineIndex * rowHeight,
      opacity,
      scale: active ? project.lyricStyle.activeScale : 1,
      active
    }));
  });
  return {
    timestampMs,
    activeGroupId: groups[activeIndex].startMs <= timestampMs && timestampMs < groups[activeIndex].endMs ? groups[activeIndex].id : null,
    items
  };
}

export default function App() {
  const [project, setProject] = useState<Project | null>(null);
  const [selectedCueId, setSelectedCueId] = useState<string | null>(null);
  const [currentMs, setCurrentMs] = useState(0);
  const [isPlaying, setIsPlaying] = useState(false);
  const [model, setModel] = useState<ModelStatus | null>(null);
  const [modelDownload, setModelDownload] = useState<number | null>(null);
  const [task, setTask] = useState<TaskEvent | null>(null);
  const [notice, setNotice] = useState("");
  const [error, setError] = useState("");
  const audio = useRef<HTMLAudioElement>(null);

  const updateProject = (updater: (previous: Project) => Project) => {
    setProject((previous) => previous ? updater(previous) : previous);
  };
  const selectedCue = project?.cues.find((cue) => cue.id === selectedCueId) ?? null;
  const duration = project?.canvas.durationMs ?? 30000;
  const sortedCues = useMemo(() => project ? [...project.cues].sort((a, b) => a.startMs - b.startMs || a.endMs - b.endMs) : [], [project]);
  const frame = useMemo(() => project ? buildPreviewFrame(project, currentMs) : null, [project, currentMs]);
  const showError = (message: unknown) => setError(String(message));
  const showNotice = (message: string) => {
    setNotice(message);
    window.setTimeout(() => setNotice(""), 4500);
  };

  useEffect(() => {
    invoke<Project>("new_project").then((next) => {
      setProject(next);
      setSelectedCueId(next.cues[0]?.id ?? null);
    }).catch(showError);
    invoke<ModelStatus>("model_status").then(setModel).catch(() => undefined);
  }, []);

  useEffect(() => {
    const subscription = listen<number>("model-download-progress", (event) => setModelDownload(event.payload));
    return () => { void subscription.then((unlisten) => unlisten()); };
  }, []);

  useEffect(() => {
    const subscription = listen<TaskEvent>("export-progress", (event) => {
      setTask(event.payload);
      if (event.payload.status === "complete") showNotice(event.payload.message);
      if (event.payload.status === "error") showError(event.payload.message);
    });
    return () => { void subscription.then((unlisten) => unlisten()); };
  }, []);

  useEffect(() => {
    if (!isPlaying) return;
    const startedAt = performance.now();
    const startedMs = currentMs;
    let frameId = 0;
    const tick = (now: number) => {
      const next = Math.min(duration, Math.round(startedMs + now - startedAt));
      setCurrentMs(next);
      if (next >= duration) { setIsPlaying(false); return; }
      frameId = requestAnimationFrame(tick);
    };
    frameId = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(frameId);
  }, [isPlaying, duration]);

  useEffect(() => {
    if (!audio.current) return;
    if (isPlaying) {
      audio.current.currentTime = currentMs / 1000;
      void audio.current.play().catch(() => setIsPlaying(false));
    } else {
      audio.current.pause();
    }
  }, [isPlaying]);

  async function importSubtitles() {
    const picked = await open({ multiple: false, filters: [{ name: "字幕", extensions: ["srt", "ass", "ssa"] }] });
    if (typeof picked !== "string") return;
    try {
      const cues = await invoke<Cue[]>("parse_subtitle_file", { path: picked });
      updateProject((previous) => ({
        ...previous,
        cues,
        canvas: { ...previous.canvas, durationMs: Math.max(previous.canvas.durationMs, ...cues.map((cue) => cue.endMs)) }
      }));
      setSelectedCueId(cues[0]?.id ?? null);
      setCurrentMs(0);
      showNotice("已导入 " + cues.length + " 条字幕。");
    } catch (reason) { showError(reason); }
  }

  async function importTranslationSubtitles() {
    const picked = await open({ multiple: false, filters: [{ name: "译文字幕", extensions: ["srt", "ass", "ssa"] }] });
    if (typeof picked !== "string") return;
    try {
      const translated = await invoke<Cue[]>("parse_subtitle_file", { path: picked });
      updateProject((previous) => ({
        ...previous,
        cues: previous.cues.map((cue) => {
          const match = translated
            .map((candidate) => {
              const overlap = Math.max(0, Math.min(cue.endMs, candidate.endMs) - Math.max(cue.startMs, candidate.startMs));
              const distance = Math.abs(cue.startMs - candidate.startMs);
              return { candidate, score: overlap > 0 ? overlap + 1_000_000 : -distance };
            })
            .sort((left, right) => right.score - left.score)[0];
          return match && match.score > -1500
            ? { ...cue, translationLines: [...match.candidate.lines] }
            : cue;
        })
      }));
      showNotice("已按时间轴合并译文字幕。现在可以在右侧选择双语排列方式。");
    } catch (reason) { showError(reason); }
  }

  function clearTranslations() {
    updateProject((previous) => ({ ...previous, cues: previous.cues.map((cue) => ({ ...cue, translationLines: [] })) }));
    showNotice("已清除全部译文。原文字幕保持不变。");
  }

  async function importAudio() {
    const picked = await open({ multiple: false, filters: [{ name: "音频", extensions: ["mp3", "wav", "m4a", "aac", "flac", "ogg"] }] });
    if (typeof picked !== "string") return;
    try {
      const info = await invoke<AudioInfo>("probe_audio", { path: picked });
      updateProject((previous) => ({
        ...previous,
        audioPath: info.path,
        canvas: { ...previous.canvas, durationMs: Math.max(info.durationMs, previous.cues.at(-1)?.endMs ?? 0) }
      }));
      showNotice("已载入音频，时长 " + formatTime(info.durationMs) + "。");
    } catch (reason) { showError(reason); }
  }

  async function downloadWhisperModel() {
    try {
      setModelDownload(0);
      const result = await invoke<ModelStatus>("download_model");
      setModel(result);
      setModelDownload(null);
      showNotice("本地 Whisper 模型已准备完成。");
    } catch (reason) { setModelDownload(null); showError(reason); }
  }

  async function transcribe() {
    if (!project?.audioPath) return showError("请先导入音频，再进行本地转写。");
    if (!model?.installed) return showError("请先下载本地 Whisper 模型。");
    try {
      setTask({ taskId: "transcribe", status: "running", message: "Whisper 正在本地转写…", progress: 0 });
      const cues = await invoke<Cue[]>("transcribe_audio", { path: project.audioPath });
      updateProject((previous) => ({
        ...previous,
        cues,
        canvas: { ...previous.canvas, durationMs: Math.max(previous.canvas.durationMs, ...cues.map((cue) => cue.endMs)) }
      }));
      setSelectedCueId(cues[0]?.id ?? null);
      setTask(null);
      showNotice("转写完成，已生成 " + cues.length + " 条可编辑字幕。");
    } catch (reason) { setTask(null); showError(reason); }
  }

  async function saveProject() {
    if (!project) return;
    const path = await save({ defaultPath: (project.name || "lyrics-project") + ".lyricsroller.json", filters: [{ name: "Lyrics Roller 项目", extensions: ["json"] }] });
    if (!path) return;
    try {
      await invoke("save_project", { path, project });
      showNotice("项目已保存。");
    } catch (reason) { showError(reason); }
  }

  async function openProject() {
    const path = await open({ multiple: false, filters: [{ name: "Lyrics Roller 项目", extensions: ["json"] }] });
    if (typeof path !== "string") return;
    try {
      const next = await invoke<Project>("load_project", { path });
      setProject(next);
      setSelectedCueId(next.cues[0]?.id ?? null);
      setCurrentMs(0);
      showNotice("项目已打开。");
    } catch (reason) { showError(reason); }
  }

  async function exportProject() {
    if (!project) return;
    const extension = project.exportSettings.format;
    const path = await save({ defaultPath: (project.name || "lyrics-roller") + "." + extension, filters: [{ name: extension.toUpperCase(), extensions: [extension] }] });
    if (!path) return;
    try {
      const exportProject = { ...project, exportSettings: { ...project.exportSettings, outputPath: path } };
      const taskId = await invoke<string>("export_video", { project: exportProject });
      setTask({ taskId, status: "running", message: "正在准备透明视频导出…", progress: 5 });
    } catch (reason) { showError(reason); }
  }

  function updateSelected(patch: Partial<Cue>) {
    if (!selectedCueId) return;
    updateProject((previous) => ({ ...previous, cues: previous.cues.map((cue) => cue.id === selectedCueId ? { ...cue, ...patch } : cue) }));
  }

  function jumpToCue(cue: Cue) {
    setSelectedCueId(cue.id);
    setIsPlaying(false);
    setCurrentMs(cue.startMs);
    if (audio.current) audio.current.currentTime = cue.startMs / 1000;
  }

  function addCue() {
    const cue = newCue(currentMs);
    updateProject((previous) => ({ ...previous, cues: [...previous.cues, cue] }));
    setSelectedCueId(cue.id);
  }

  function removeSelected() {
    if (!selectedCueId) return;
    updateProject((previous) => {
      const cues = previous.cues.filter((cue) => cue.id !== selectedCueId);
      setSelectedCueId(cues[0]?.id ?? null);
      return { ...previous, cues };
    });
  }

  function splitSelected() {
    if (!selectedCue || currentMs <= selectedCue.startMs + 80 || currentMs >= selectedCue.endMs - 80) {
      return showError("请把播放头放在当前字幕的开始与结束之间再拆分。");
    }
    const text = selectedCue.lines.join("\n");
    const halfway = Math.ceil(text.length / 2);
    const left = text.slice(0, halfway).trim() || text;
    const right = text.slice(halfway).trim() || text;
    const translationText = selectedCue.translationLines.join("\n");
    const translationHalfway = Math.ceil(translationText.length / 2);
    const leftTranslation = translationText ? translationText.slice(0, translationHalfway).trim() : "";
    const rightTranslation = translationText ? translationText.slice(translationHalfway).trim() : "";
    const next = { ...selectedCue, id: crypto.randomUUID(), startMs: currentMs, lines: right.split("\n"), translationLines: rightTranslation ? rightTranslation.split("\n") : [] };
    updateProject((previous) => ({
      ...previous,
      cues: previous.cues.flatMap((cue) => cue.id === selectedCue.id
        ? [{ ...cue, endMs: currentMs, lines: left.split("\n"), translationLines: leftTranslation ? leftTranslation.split("\n") : [] }, next] : [cue])
    }));
    setSelectedCueId(next.id);
  }

  function mergeWithNext() {
    if (!selectedCue) return;
    const index = sortedCues.findIndex((cue) => cue.id === selectedCue.id);
    const next = sortedCues[index + 1];
    if (!next) return showError("当前已经是最后一条字幕。");
    updateProject((previous) => ({
      ...previous,
      cues: previous.cues.filter((cue) => cue.id !== next.id).map((cue) => cue.id === selectedCue.id
        ? { ...cue, endMs: Math.max(cue.endMs, next.endMs), lines: [...cue.lines, ...next.lines], translationLines: [...cue.translationLines, ...next.translationLines] } : cue)
    }));
  }

  if (!project) return <div className="app-loading"><LoaderCircle aria-label="正在载入编辑器" /> 正在载入 Lyrics Roller…</div>;

  const anchor = project.lyricStyle.alignment === "left" ? "start" : project.lyricStyle.alignment === "right" ? "end" : "middle";
  const isBusy = task?.status === "running";
  const exportLabel = project.exportSettings.background === "transparent" ? "导出透明视频" : "导出视频";

  return <div className="app-shell">
    <a className="skip-link" href="#workspace">跳到编辑区</a>
    <header className="topbar">
      <div className="brand"><Music2 size={18} aria-hidden="true" /><span>Lyrics Roller</span></div>
      <div className="project-name"><label htmlFor="project-name">项目</label><input id="project-name" value={project.name} onChange={(event) => updateProject((value) => ({ ...value, name: event.target.value }))} /></div>
      <div className="top-actions">
        <button className="icon-button" onClick={openProject} aria-label="打开项目"><FolderOpen size={18} /></button>
        <button className="button secondary" onClick={saveProject}><Save size={17} />保存</button>
        <button className="button primary" onClick={exportProject} disabled={isBusy}><Download size={17} />{exportLabel}</button>
      </div>
    </header>

    <main id="workspace" className="workspace">
      <aside className="cue-panel" aria-label="字幕列表">
        <div className="panel-title"><div className="panel-heading"><h1>字幕</h1><span>{sortedCues.length} 段</span></div><button className="icon-button primary-icon" onClick={addCue} aria-label="新增字幕"><Plus size={18} /></button></div>
        <div className="import-grid">
          <button className="import-button" onClick={importSubtitles} title="支持 SRT、ASS、SSA"><FileText size={18} />导入字幕</button>
          <button className="import-button" onClick={importAudio}><FileAudio size={18} />导入音频</button>
        </div>
        <div className="audio-card">
          <div className="audio-card-head"><span>本地转写</span><span className={"status " + (model?.installed ? "ready" : "")}>{model?.installed ? "模型就绪" : "需要模型"}</span></div>
          <p>{project.audioPath ? project.audioPath.split("/").at(-1) : "尚未载入音频"}</p>
          {!model?.installed
            ? <button className="text-action" onClick={downloadWhisperModel} disabled={modelDownload !== null}>{modelDownload !== null ? <><LoaderCircle className="spin" size={15} />下载中 {modelDownload}%</> : <><Download size={15} />下载 Whisper 模型</>}</button>
            : <button className="text-action" onClick={transcribe} disabled={!project.audioPath || isBusy}><Captions size={15} />从音频生成字幕</button>}
        </div>
        <div className="cue-list">
          {sortedCues.map((cue, index) => <button key={cue.id} className={"cue-row " + (cue.id === selectedCueId ? "selected" : "")} onClick={() => jumpToCue(cue)} title={"跳转到 " + formatTime(cue.startMs)}>
            <span className="cue-index">{String(index + 1).padStart(2, "0")}</span>
            <span className="cue-copy"><strong>{cue.lines.join(" / ")}</strong><small>{formatTime(cue.startMs)} — {formatTime(cue.endMs)}</small></span>
            {frame?.activeGroupId === cue.id && <span className="live-dot" aria-label="正在显示" />}
          </button>)}
        </div>
      </aside>

      <section className="preview-panel" aria-label="预览">
        <div className="preview-head"><h2>预览</h2><span className="canvas-meta">{project.canvas.width} × {project.canvas.height} · {project.canvas.frameRate} FPS</span></div>
        <div className="stage-wrap"><div className={"stage stage-" + project.previewBackground} style={{ width: "min(100%, calc((100vh - 224px) * " + (project.canvas.width / project.canvas.height) + "))", aspectRatio: project.canvas.width + " / " + project.canvas.height, backgroundColor: project.previewBackground === "custom" ? project.previewCustomColor : undefined }}>
          <svg viewBox={"0 0 " + project.canvas.width + " " + project.canvas.height} role="img" aria-label="滚动歌词实时预览">
            <defs>
              <linearGradient id="edgeMask" x1="0" x2="0" y1="0" y2="1"><stop offset="0" stopColor="black" /><stop offset=".14" stopColor="white" /><stop offset=".86" stopColor="white" /><stop offset="1" stopColor="black" /></linearGradient>
              <mask id="lyricsMask"><rect width="100%" height="100%" fill="url(#edgeMask)" /></mask>
            </defs>
            <g mask="url(#lyricsMask)">{frame?.items.map((item, index) => <text key={item.cueId + "-" + index} x={item.x} y={item.y} textAnchor={anchor} dominantBaseline="middle"
              fill={item.active ? project.lyricStyle.activeColor : project.lyricStyle.inactiveColor} stroke={project.lyricStyle.strokeColor} strokeWidth={project.lyricStyle.strokeWidth} paintOrder="stroke"
              style={{ fontFamily: project.lyricStyle.fontFamily, fontSize: project.lyricStyle.fontSize, fontWeight: item.active ? 700 : 500, opacity: item.opacity, filter: project.lyricStyle.shadowOffset > 0 ? "drop-shadow(" + project.lyricStyle.shadowOffset + "px " + project.lyricStyle.shadowOffset + "px 2px " + project.lyricStyle.shadowColor + ")" : undefined }}
              transform={"translate(" + item.x + " " + item.y + ") scale(" + item.scale + ") translate(" + -item.x + " " + -item.y + ")"}
            >{item.text}</text>)}</g>
            <line x1="7%" x2="93%" y1={(project.lyricStyle.focusPosition * 100) + "%"} y2={(project.lyricStyle.focusPosition * 100) + "%"} className="focus-guide" />
          </svg>
        </div></div>
        <div className="transport">
          <button className="play-button" onClick={() => setIsPlaying((value) => !value)} aria-label={isPlaying ? "暂停预览" : "播放预览"}>{isPlaying ? <Pause size={19} fill="currentColor" /> : <Play size={19} fill="currentColor" />}</button>
          <span className="time-code">{formatTime(currentMs)}</span>
          <input className="scrubber" aria-label="预览时间" type="range" min="0" max={duration} value={currentMs} onChange={(event) => { setIsPlaying(false); setCurrentMs(Number(event.target.value)); }} />
          <span className="time-code muted">{formatTime(duration)}</span>
          <button className="button ghost" onClick={() => { setIsPlaying(false); setCurrentMs(0); }}><RotateCcw size={15} />回到开头</button>
        </div>
        {project.audioPath && <audio ref={audio} src={convertFileSrc(project.audioPath)} preload="metadata" />}
      </section>

      <aside className="inspector" aria-label="属性检查器">
        <div className="inspector-head"><Settings2 size={18} /><h2>检查器</h2></div>
        {selectedCue && <CueEditor cue={selectedCue} onUpdate={updateSelected} onDelete={removeSelected} onSplit={splitSelected} onMerge={mergeWithNext} />}
        <TranslationEditor project={project} updateProject={updateProject} onImport={importTranslationSubtitles} onClear={clearTranslations} />
        <StyleEditor project={project} updateProject={updateProject} />
        <PreviewBackground project={project} updateProject={updateProject} />
        <ExportSettings project={project} updateProject={updateProject} />
      </aside>
    </main>

    {(notice || error || task?.status === "running") && <div className={"toast " + (error ? "error" : "")} role={error ? "alert" : "status"} aria-live="polite">
      {error ? <><strong>需要处理</strong><span>{error}</span><button onClick={() => setError("")}>关闭</button></> : task?.status === "running" ? <><LoaderCircle className="spin" size={17} /><span>{task.message}</span><strong className="task-percent">{task.progress}%</strong>{task.taskId !== "transcribe" && <button onClick={() => invoke("cancel_export", { taskId: task.taskId }).catch(showError)}>取消</button>}</> : <span>{notice}</span>}
    </div>}
  </div>;
}

function CueEditor({ cue, onUpdate, onDelete, onSplit, onMerge }: { cue: Cue; onUpdate: (patch: Partial<Cue>) => void; onDelete: () => void; onSplit: () => void; onMerge: () => void }) {
  const updateTime = (field: "startMs" | "endMs", value: string) => {
    const ms = parseTime(value);
    if (ms !== null) onUpdate({ [field]: ms });
  };
  return <section className="editor-section">
    <span className="section-label">选中歌词</span>
    <label>开始时间<input className="mono" key={cue.id + "-start"} defaultValue={formatTime(cue.startMs)} onBlur={(event) => updateTime("startMs", event.target.value)} /></label>
    <label>结束时间<input className="mono" key={cue.id + "-end"} defaultValue={formatTime(cue.endMs)} onBlur={(event) => updateTime("endMs", event.target.value)} /></label>
    <label>歌词文本<textarea value={cue.lines.join("\n")} rows={4} onChange={(event) => onUpdate({ lines: event.target.value.split("\n") })} /></label>
    <label>译文（可选）<textarea value={cue.translationLines.join("\n")} rows={3} placeholder="可导入译文 SRT，也可以直接编辑" onChange={(event) => onUpdate({ translationLines: event.target.value.split("\n") })} /></label>
    <div className="editor-actions"><button className="small-button" onClick={onSplit}><Scissors size={15} />按播放头拆分</button><button className="small-button" onClick={onMerge}><ChevronDown size={15} />与下一条合并</button><button className="small-button destructive" onClick={onDelete}><Trash2 size={15} />删除</button></div>
  </section>;
}

function TranslationEditor({ project, updateProject, onImport, onClear }: { project: Project; updateProject: (updater: (previous: Project) => Project) => void; onImport: () => void; onClear: () => void }) {
  const settings = project.translationSettings;
  const patch = (value: Partial<Project["translationSettings"]>) => updateProject((previous) => ({ ...previous, translationSettings: { ...previous.translationSettings, ...value } }));
  const hasTranslations = project.cues.some((cue) => cue.translationLines.length > 0);
  return <section className="editor-section translation-section">
    <span className="section-label"><Languages size={13} />翻译与双语</span>
    <div className="field-pair">
      <label>原文语言<select value={settings.sourceLanguage} onChange={(event) => patch({ sourceLanguage: event.target.value })}>
        <option value="auto">自动检测</option><option value="en">英语</option><option value="zh">中文</option><option value="ja">日语</option><option value="ko">韩语</option>
      </select></label>
      <label>目标语言<select value={settings.targetLanguage} onChange={(event) => patch({ targetLanguage: event.target.value })}>
        <option value="zh">中文</option><option value="en">英语</option><option value="ja">日语</option><option value="ko">韩语</option>
      </select></label>
    </div>
    <label>显示方式<select value={settings.layout} onChange={(event) => patch({ layout: event.target.value as TranslationLayout })}>
      <option value="original">仅显示原文</option>
      <option value="original-translation">原文在上，译文在下</option>
      <option value="translation-original">译文在上，原文在下</option>
      <option value="translation">仅显示译文</option>
    </select></label>
    <div className="editor-actions translation-actions">
      <button className="small-button" onClick={onImport}><Upload size={14} />导入译文 SRT / ASS</button>
      <button className="small-button" onClick={onClear} disabled={!hasTranslations}><Eraser size={14} />清除译文</button>
    </div>
    <p className="export-note">按开始/结束时间自动匹配译文；也可以直接在选中字幕中编辑。语言选项会保存到项目，当前版本不会把歌词上传到第三方翻译服务。</p>
  </section>;
}

function StyleEditor({ project, updateProject }: { project: Project; updateProject: (updater: (previous: Project) => Project) => void }) {
  const style = project.lyricStyle;
  const patch = (value: Partial<Project["lyricStyle"]>) => updateProject((previous) => ({ ...previous, lyricStyle: { ...previous.lyricStyle, ...value } }));
  const number = (key: keyof Project["lyricStyle"], value: string) => patch({ [key]: Number(value) } as Partial<Project["lyricStyle"]>);
  const chooseFont = async () => {
    const picked = await open({ multiple: false, filters: [{ name: "字体", extensions: ["ttf", "otf", "ttc"] }] });
    if (typeof picked === "string") {
      patch({ fontPath: picked, fontFamily: picked.split("/").at(-1)?.replace(/\.(ttf|otf|ttc)$/i, "") ?? style.fontFamily });
    }
  };
  return <section className="editor-section style-section">
    <span className="section-label">歌词样式</span>
    <label>字体<input value={style.fontFamily} onChange={(event) => patch({ fontFamily: event.target.value })} /></label>
    <button className="small-button" onClick={chooseFont}><FileText size={15} />{style.fontPath ? "已选择本地字体" : "选择本地字体文件"}</button>
    <div className="field-pair"><label>字号<input type="number" min="12" max="240" value={style.fontSize} onChange={(event) => number("fontSize", event.target.value)} /></label><label>行距<input type="number" min="0" max="120" value={style.lineGap} onChange={(event) => number("lineGap", event.target.value)} /></label></div>
    <div className="color-grid"><label>高亮<input type="color" value={style.activeColor} onChange={(event) => patch({ activeColor: event.target.value })} /></label><label>普通<input type="color" value={style.inactiveColor} onChange={(event) => patch({ inactiveColor: event.target.value })} /></label><label>描边<input type="color" value={style.strokeColor} onChange={(event) => patch({ strokeColor: event.target.value })} /></label></div>
    <div className="field-pair"><label>描边<input type="number" min="0" max="20" step=".5" value={style.strokeWidth} onChange={(event) => number("strokeWidth", event.target.value)} /></label><label>高亮缩放<input type="number" min=".5" max="2" step=".01" value={style.activeScale} onChange={(event) => number("activeScale", event.target.value)} /></label></div>
    <div className="field-pair"><label>阴影颜色<input type="color" value={style.shadowColor.slice(0, 7)} onChange={(event) => patch({ shadowColor: event.target.value })} /></label><label>阴影偏移<input type="number" min="0" max="30" value={style.shadowOffset} onChange={(event) => number("shadowOffset", event.target.value)} /></label></div>
    <label>转场时长（毫秒）<input type="number" min="0" max="1000" value={style.transitionMs} onChange={(event) => number("transitionMs", event.target.value)} /></label>
    <label>高亮位置 <output>{Math.round(style.focusPosition * 100)}%</output><input type="range" min=".1" max=".9" step=".01" value={style.focusPosition} onChange={(event) => number("focusPosition", event.target.value)} /></label>
    <label>普通透明度 <output>{Math.round(style.inactiveOpacity * 100)}%</output><input type="range" min="0" max="1" step=".01" value={style.inactiveOpacity} onChange={(event) => number("inactiveOpacity", event.target.value)} /></label>
    <div className="align-row" role="group" aria-label="歌词对齐方式"><button className={style.alignment === "left" ? "active" : ""} onClick={() => patch({ alignment: "left" })} aria-label="左对齐"><AlignLeft size={17} /></button><button className={style.alignment === "center" ? "active" : ""} onClick={() => patch({ alignment: "center" })} aria-label="居中对齐"><AlignCenter size={17} /></button><button className={style.alignment === "right" ? "active" : ""} onClick={() => patch({ alignment: "right" })} aria-label="右对齐"><AlignRight size={17} /></button></div>
  </section>;
}

function ExportSettings({ project, updateProject }: { project: Project; updateProject: (updater: (previous: Project) => Project) => void }) {
  const settings = project.exportSettings;
  const setFormat = (format: "mov" | "webm") => updateProject((previous) => ({ ...previous, exportSettings: { ...previous.exportSettings, format } }));
  const setBackground = (background: ExportBackground) => updateProject((previous) => ({ ...previous, exportSettings: { ...previous.exportSettings, background } }));
  const setCustomBackground = (backgroundColor: string) => updateProject((previous) => ({ ...previous, exportSettings: { ...previous.exportSettings, background: "custom", backgroundColor } }));
  const backgroundNote = settings.background === "transparent"
    ? "透明背景：保留 Alpha，适合合成。"
    : settings.background === "green"
      ? "绿幕背景：输出不透明纯色，适合色键抠像。"
      : settings.background === "black"
        ? "黑底：输出不透明纯色，适合直接叠加或后期抠像。"
        : "自定义纯色：输出不透明背景，适合指定色键。";
  return <section className="editor-section export-section">
    <span className="section-label">输出设置</span>
    <div className="field-pair"><label>宽度<input type="number" min="64" max="7680" value={project.canvas.width} onChange={(event) => updateProject((previous) => ({ ...previous, canvas: { ...previous.canvas, width: Number(event.target.value) } }))} /></label><label>高度<input type="number" min="64" max="7680" value={project.canvas.height} onChange={(event) => updateProject((previous) => ({ ...previous, canvas: { ...previous.canvas, height: Number(event.target.value) } }))} /></label></div>
    <div className="field-pair"><label>帧率<input type="number" min="1" max="120" value={project.canvas.frameRate} onChange={(event) => updateProject((previous) => ({ ...previous, canvas: { ...previous.canvas, frameRate: Number(event.target.value) } }))} /></label><label>时长（秒）<input type="number" min="1" value={Math.round(project.canvas.durationMs / 1000)} onChange={(event) => updateProject((previous) => ({ ...previous, canvas: { ...previous.canvas, durationMs: Number(event.target.value) * 1000 } }))} /></label></div>
    <div className="format-select"><button className={settings.format === "webm" ? "selected" : ""} onClick={() => setFormat("webm")}><strong>WebM</strong><small>VP9 Alpha · 更小</small></button><button className={settings.format === "mov" ? "selected" : ""} onClick={() => setFormat("mov")}><strong>MOV</strong><small>ProRes 4444 · 剪辑</small></button></div>
    <span className="field-caption">输出背景</span>
    <div className="export-background-grid" role="group" aria-label="选择导出背景">
      <button className={"export-background-button transparent-bg " + (settings.background === "transparent" ? "selected" : "")} onClick={() => setBackground("transparent")} aria-pressed={settings.background === "transparent"}><span className="export-bg-swatch" /><span className="export-bg-copy"><strong>透明</strong><small>保留 Alpha</small></span></button>
      <button className={"export-background-button black-bg " + (settings.background === "black" ? "selected" : "")} onClick={() => setBackground("black")} aria-pressed={settings.background === "black"}><span className="export-bg-swatch" /><span className="export-bg-copy"><strong>黑底</strong><small>#000000</small></span></button>
      <button className={"export-background-button green-bg " + (settings.background === "green" ? "selected" : "")} onClick={() => setBackground("green")} aria-pressed={settings.background === "green"}><span className="export-bg-swatch" /><span className="export-bg-copy"><strong>绿幕</strong><small>#00FF00</small></span></button>
      <label className={"export-background-button custom-bg " + (settings.background === "custom" ? "selected" : "")} role="button" aria-pressed={settings.background === "custom"}>
        <input type="color" value={settings.backgroundColor} onChange={(event) => setCustomBackground(event.target.value)} aria-label="自定义导出背景颜色" />
        <span className="export-bg-swatch" style={{ background: settings.backgroundColor }} /><span className="export-bg-copy"><strong>自定义</strong><small>{settings.backgroundColor.toUpperCase()}</small></span>
      </label>
    </div>
    <label className="checkbox"><input type="checkbox" checked={settings.includeAudio} disabled={!project.audioPath} onChange={(event) => updateProject((previous) => ({ ...previous, exportSettings: { ...previous.exportSettings, includeAudio: event.target.checked } }))} />包含原始音频</label>
    <p className="export-note">{project.canvas.width}×{project.canvas.height} · {project.canvas.frameRate} FPS · {backgroundNote}</p>
  </section>;
}

function PreviewBackground({ project, updateProject }: { project: Project; updateProject: (updater: (previous: Project) => Project) => void }) {
  const setBackground = (previewBackground: PreviewBackground) => {
    updateProject((previous) => ({ ...previous, previewBackground }));
  };
  return <section className="editor-section preview-background-section">
    <span className="section-label">预览背景</span>
    <div className="background-options" role="group" aria-label="选择预览背景">
      <button className={"background-option dark-option " + (project.previewBackground === "dark" ? "selected" : "")} onClick={() => setBackground("dark")} aria-label="深色背景"><span /></button>
      <button className={"background-option black-option " + (project.previewBackground === "black" ? "selected" : "")} onClick={() => setBackground("black")} aria-label="纯黑背景"><span /></button>
      <button className={"background-option white-option " + (project.previewBackground === "white" ? "selected" : "")} onClick={() => setBackground("white")} aria-label="纯白背景"><span /></button>
      <button className={"background-option checker-option " + (project.previewBackground === "checkerboard" ? "selected" : "")} onClick={() => setBackground("checkerboard")} aria-label="透明棋盘格背景"><span /></button>
      <label className={"background-option custom-option " + (project.previewBackground === "custom" ? "selected" : "")} aria-label="自定义颜色">
        <input type="color" value={project.previewCustomColor} onChange={(event) => updateProject((previous) => ({ ...previous, previewBackground: "custom", previewCustomColor: event.target.value }))} />
        <span />
      </label>
    </div>
    <p className="export-note">仅影响预览，不会写入导出视频；导出底色请在“输出设置”中选择。</p>
  </section>;
}
