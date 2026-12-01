import React, { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  ArrowUpRight,
  Check,
  Circle,
  Copy,
  Crop,
  Eraser,
  Highlighter,
  Minus,
  Pen,
  Redo2,
  Save,
  Shapes,
  Square,
  Undo2,
  X,
} from "lucide-react";
import { PeggedItem } from "../types";

type ToolKind = "pen" | "highlighter" | "eraser" | "shape" | "crop";
type ShapeKind = "rect" | "circle" | "arrow" | "line";

interface Point {
  x: number;
  y: number;
}

interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

type DrawOp =
  | {
      kind: "stroke";
      tool: "pen" | "highlighter";
      points: Point[];
      color: string;
      size: number;
    }
  | {
      kind: "shape";
      shape: ShapeKind;
      start: Point;
      end: Point;
      color: string;
      size: number;
    };

interface EditorSnapshot {
  image: HTMLImageElement | HTMLCanvasElement;
  ops: DrawOp[];
}

interface Props {
  item: PeggedItem;
  onClose: () => void;
  onSaved: () => void;
}

const COLORS = [
  "#ef4444",
  "#f59e0b",
  "#22c55e",
  "#38bdf8",
  "#a855f7",
  "#ffffff",
  "#0f172a",
];

const SIZES = [3, 6, 12, 20];

function distToSegment(p: Point, a: Point, b: Point): number {
  const dx = b.x - a.x;
  const dy = b.y - a.y;
  const lenSq = dx * dx + dy * dy;
  if (lenSq === 0) return Math.hypot(p.x - a.x, p.y - a.y);
  const t = Math.max(0, Math.min(1, ((p.x - a.x) * dx + (p.y - a.y) * dy) / lenSq));
  return Math.hypot(p.x - (a.x + t * dx), p.y - (a.y + t * dy));
}

function hitTestOp(op: DrawOp, pt: Point, radius: number): boolean {
  if (op.kind === "stroke") {
    const r = radius + op.size * 0.5;
    for (let i = 0; i < op.points.length; i++) {
      if (i === 0 && Math.hypot(pt.x - op.points[0].x, pt.y - op.points[0].y) <= r) {
        return true;
      }
      if (i > 0 && distToSegment(pt, op.points[i - 1], op.points[i]) <= r) {
        return true;
      }
    }
    return false;
  }

  const r = radius + op.size * 0.5;
  if (op.shape === "line" || op.shape === "arrow") {
    return distToSegment(pt, op.start, op.end) <= r;
  }
  const minX = Math.min(op.start.x, op.end.x) - r;
  const maxX = Math.max(op.start.x, op.end.x) + r;
  const minY = Math.min(op.start.y, op.end.y) - r;
  const maxY = Math.max(op.start.y, op.end.y) + r;
  return pt.x >= minX && pt.x <= maxX && pt.y >= minY && pt.y <= maxY;
}

function drawOp(ctx: CanvasRenderingContext2D, op: DrawOp) {
  ctx.save();
  ctx.strokeStyle = op.color;
  ctx.fillStyle = op.color;
  ctx.lineWidth = op.size;
  ctx.lineCap = "round";
  ctx.lineJoin = "round";

  if (op.kind === "stroke") {
    if (op.tool === "highlighter") {
      ctx.globalAlpha = 0.36;
      ctx.lineWidth = op.size * 2.4;
    }
    const pts = op.points;
    if (pts.length === 1) {
      ctx.beginPath();
      ctx.arc(pts[0].x, pts[0].y, ctx.lineWidth / 2, 0, Math.PI * 2);
      ctx.fill();
    } else if (pts.length > 1) {
      ctx.beginPath();
      ctx.moveTo(pts[0].x, pts[0].y);
      for (let i = 1; i < pts.length - 1; i++) {
        const mx = (pts[i].x + pts[i + 1].x) / 2;
        const my = (pts[i].y + pts[i + 1].y) / 2;
        ctx.quadraticCurveTo(pts[i].x, pts[i].y, mx, my);
      }
      const last = pts[pts.length - 1];
      ctx.lineTo(last.x, last.y);
      ctx.stroke();
    }
    ctx.restore();
    return;
  }

  const { start, end, shape } = op;
  const w = end.x - start.x;
  const h = end.y - start.y;

  if (shape === "rect") {
    ctx.strokeRect(start.x, start.y, w, h);
  } else if (shape === "circle") {
    ctx.beginPath();
    ctx.ellipse(
      start.x + w / 2,
      start.y + h / 2,
      Math.abs(w / 2),
      Math.abs(h / 2),
      0,
      0,
      Math.PI * 2
    );
    ctx.stroke();
  } else if (shape === "line") {
    ctx.beginPath();
    ctx.moveTo(start.x, start.y);
    ctx.lineTo(end.x, end.y);
    ctx.stroke();
  } else if (shape === "arrow") {
    const angle = Math.atan2(end.y - start.y, end.x - start.x);
    const headLen = Math.max(12, op.size * 3.2);
    ctx.beginPath();
    ctx.moveTo(start.x, start.y);
    ctx.lineTo(end.x, end.y);
    ctx.stroke();

    ctx.beginPath();
    ctx.moveTo(end.x, end.y);
    ctx.lineTo(
      end.x - headLen * Math.cos(angle - Math.PI / 6),
      end.y - headLen * Math.sin(angle - Math.PI / 6)
    );
    ctx.lineTo(
      end.x - headLen * Math.cos(angle + Math.PI / 6),
      end.y - headLen * Math.sin(angle + Math.PI / 6)
    );
    ctx.closePath();
    ctx.fill();
  }

  ctx.restore();
}

export const ImageEditorModal: React.FC<Props> = ({ item, onClose, onSaved }) => {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const [snapshot, setSnapshot] = useState<EditorSnapshot | null>(null);
  const [undoStack, setUndoStack] = useState<EditorSnapshot[]>([]);
  const [redoStack, setRedoStack] = useState<EditorSnapshot[]>([]);
  const [activeOp, setActiveOp] = useState<DrawOp | null>(null);

  const [tool, setTool] = useState<ToolKind>("pen");
  const [shapeKind, setShapeKind] = useState<ShapeKind>("rect");
  const [color, setColor] = useState("#ef4444");
  const [size, setSize] = useState(6);
  const [showOptions, setShowOptions] = useState(false);

  const [cropRect, setCropRect] = useState<Rect | null>(null);
  const cropDragStart = useRef<Point | null>(null);
  const isDrawing = useRef(false);
  const erasedInDrag = useRef(false);
  const preEraseOps = useRef<DrawOp[] | null>(null);

  const [copiedFlash, setCopiedFlash] = useState(false);
  const [savedFlash, setSavedFlash] = useState(false);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let cancelled = false;
    let objectUrl: string | null = null;

    invoke<ArrayBuffer>("get_item_image_bytes", { id: item.id })
      .then((buf) => {
        if (cancelled) return;
        const blob = new Blob([buf]);
        objectUrl = URL.createObjectURL(blob);
        const img = new Image();
        img.onload = () => {
          if (cancelled) return;
          setSnapshot({ image: img, ops: [] });
          setUndoStack([]);
          setRedoStack([]);
        };
        img.src = objectUrl;
      })
      .catch((err) => {
        console.error("Failed to load image bytes:", err);
      });

    return () => {
      cancelled = true;
      if (objectUrl) URL.revokeObjectURL(objectUrl);
    };
  }, [item.id, item.path]);

  const getBaseSize = (src: HTMLImageElement | HTMLCanvasElement) =>
    src instanceof HTMLImageElement
      ? { w: src.naturalWidth, h: src.naturalHeight }
      : { w: src.width, h: src.height };

  const renderCanvas = useCallback(() => {
    const canvas = canvasRef.current;
    if (!canvas || !snapshot) return;
    const { w, h } = getBaseSize(snapshot.image);
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w;
      canvas.height = h;
    }
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    ctx.clearRect(0, 0, w, h);
    ctx.drawImage(snapshot.image, 0, 0, w, h);
    for (const op of snapshot.ops) {
      drawOp(ctx, op);
    }
    if (activeOp) {
      drawOp(ctx, activeOp);
    }

    if (tool === "crop" && cropRect && cropRect.w > 2 && cropRect.h > 2) {
      ctx.save();
      ctx.fillStyle = "rgba(0, 0, 0, 0.55)";
      ctx.beginPath();
      ctx.rect(0, 0, w, h);
      ctx.rect(cropRect.x, cropRect.y, cropRect.w, cropRect.h);
      ctx.fill("evenodd");

      ctx.strokeStyle = "#38bdf8";
      ctx.lineWidth = Math.max(2, Math.round(Math.max(w, h) / 400));
      ctx.strokeRect(cropRect.x, cropRect.y, cropRect.w, cropRect.h);
      ctx.restore();
    }
  }, [snapshot, activeOp, tool, cropRect]);

  useEffect(() => {
    renderCanvas();
  }, [renderCanvas]);

  const pushSnapshot = useCallback(
    (next: EditorSnapshot) => {
      if (snapshot) {
        setUndoStack((prev) => [...prev, snapshot]);
      }
      setRedoStack([]);
      setSnapshot(next);
    },
    [snapshot]
  );

  const handleUndo = useCallback(() => {
    if (undoStack.length === 0 || !snapshot) return;
    const prev = undoStack[undoStack.length - 1];
    setUndoStack((s) => s.slice(0, -1));
    setRedoStack((s) => [...s, snapshot]);
    setSnapshot(prev);
    setCropRect(null);
  }, [undoStack, snapshot]);

  const handleRedo = useCallback(() => {
    if (redoStack.length === 0 || !snapshot) return;
    const next = redoStack[redoStack.length - 1];
    setRedoStack((s) => s.slice(0, -1));
    setUndoStack((s) => [...s, snapshot]);
    setSnapshot(next);
    setCropRect(null);
  }, [redoStack, snapshot]);

  const applyCrop = useCallback(() => {
    if (!snapshot || !cropRect || cropRect.w < 8 || cropRect.h < 8) return;
    const { w, h } = getBaseSize(snapshot.image);
    const x = Math.max(0, Math.round(cropRect.x));
    const y = Math.max(0, Math.round(cropRect.y));
    const cw = Math.min(w - x, Math.round(cropRect.w));
    const ch = Math.min(h - y, Math.round(cropRect.h));
    if (cw < 4 || ch < 4) return;

    const full = document.createElement("canvas");
    full.width = w;
    full.height = h;
    const fctx = full.getContext("2d");
    if (!fctx) return;
    fctx.drawImage(snapshot.image, 0, 0, w, h);
    for (const op of snapshot.ops) {
      drawOp(fctx, op);
    }

    const cropped = document.createElement("canvas");
    cropped.width = cw;
    cropped.height = ch;
    const cctx = cropped.getContext("2d");
    if (!cctx) return;
    cctx.drawImage(full, x, y, cw, ch, 0, 0, cw, ch);

    pushSnapshot({ image: cropped, ops: [] });
    setCropRect(null);
    setTool("pen");
  }, [snapshot, cropRect, pushSnapshot]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        if (cropRect) {
          setCropRect(null);
        } else {
          onClose();
        }
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "z") {
        e.preventDefault();
        e.stopPropagation();
        if (e.shiftKey) handleRedo();
        else handleUndo();
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "y") {
        e.preventDefault();
        e.stopPropagation();
        handleRedo();
      } else if (e.key === "Enter" && tool === "crop" && cropRect) {
        e.preventDefault();
        applyCrop();
      }
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => window.removeEventListener("keydown", onKeyDown, true);
  }, [onClose, handleUndo, handleRedo, tool, cropRect, applyCrop]);

  const toCanvasPoint = (e: React.PointerEvent<HTMLCanvasElement>): Point => {
    const canvas = canvasRef.current!;
    const rect = canvas.getBoundingClientRect();
    return {
      x: ((e.clientX - rect.left) / rect.width) * canvas.width,
      y: ((e.clientY - rect.top) / rect.height) * canvas.height,
    };
  };

  const handlePointerDown = (e: React.PointerEvent<HTMLCanvasElement>) => {
    if (e.button !== 0 || !snapshot) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    setShowOptions(false);
    const pt = toCanvasPoint(e);

    if (tool === "crop") {
      cropDragStart.current = pt;
      setCropRect({ x: pt.x, y: pt.y, w: 0, h: 0 });
      return;
    }

    if (tool === "eraser") {
      isDrawing.current = true;
      erasedInDrag.current = false;
      preEraseOps.current = snapshot.ops;
      const radius = Math.max(12, size * 2);
      const filtered = snapshot.ops.filter((op) => !hitTestOp(op, pt, radius));
      if (filtered.length !== snapshot.ops.length) {
        erasedInDrag.current = true;
        setSnapshot({ ...snapshot, ops: filtered });
      }
      return;
    }

    isDrawing.current = true;
    if (tool === "pen" || tool === "highlighter") {
      setActiveOp({
        kind: "stroke",
        tool,
        points: [pt],
        color,
        size,
      });
    } else if (tool === "shape") {
      setActiveOp({
        kind: "shape",
        shape: shapeKind,
        start: pt,
        end: pt,
        color,
        size,
      });
    }
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLCanvasElement>) => {
    if (!snapshot) return;
    const pt = toCanvasPoint(e);

    if (tool === "crop" && cropDragStart.current) {
      const s = cropDragStart.current;
      setCropRect({
        x: Math.min(s.x, pt.x),
        y: Math.min(s.y, pt.y),
        w: Math.abs(pt.x - s.x),
        h: Math.abs(pt.y - s.y),
      });
      return;
    }

    if (!isDrawing.current) return;

    if (tool === "eraser") {
      const radius = Math.max(12, size * 2);
      const filtered = snapshot.ops.filter((op) => !hitTestOp(op, pt, radius));
      if (filtered.length !== snapshot.ops.length) {
        erasedInDrag.current = true;
        setSnapshot({ ...snapshot, ops: filtered });
      }
      return;
    }

    setActiveOp((prev) => {
      if (!prev) return prev;
      if (prev.kind === "stroke") {
        return { ...prev, points: [...prev.points, pt] };
      }
      return { ...prev, end: pt };
    });
  };

  const handlePointerUp = () => {
    if (tool === "crop") {
      cropDragStart.current = null;
      return;
    }

    if (!isDrawing.current) return;
    isDrawing.current = false;

    if (tool === "eraser") {
      if (erasedInDrag.current && preEraseOps.current && snapshot) {
        setUndoStack((prev) => [
          ...prev,
          { image: snapshot.image, ops: preEraseOps.current! },
        ]);
        setRedoStack([]);
      }
      preEraseOps.current = null;
      erasedInDrag.current = false;
      return;
    }

    if (activeOp && snapshot) {
      pushSnapshot({ image: snapshot.image, ops: [...snapshot.ops, activeOp] });
      setActiveOp(null);
    }
  };

  const exportPngBytes = async (): Promise<number[] | null> => {
    if (!snapshot) return null;
    const { w, h } = getBaseSize(snapshot.image);
    const out = document.createElement("canvas");
    out.width = w;
    out.height = h;
    const ctx = out.getContext("2d");
    if (!ctx) return null;
    ctx.drawImage(snapshot.image, 0, 0, w, h);
    for (const op of snapshot.ops) {
      drawOp(ctx, op);
    }
    const blob = await new Promise<Blob | null>((resolve) =>
      out.toBlob((b) => resolve(b), "image/png")
    );
    if (!blob) return null;
    const buf = await blob.arrayBuffer();
    return Array.from(new Uint8Array(buf));
  };

  const handleCopy = async () => {
    if (busy) return;
    setBusy(true);
    try {
      const bytes = await exportPngBytes();
      if (bytes) {
        const ok = await invoke<boolean>("copy_image_bytes", { pngBytes: bytes });
        if (ok) {
          setCopiedFlash(true);
          window.setTimeout(() => setCopiedFlash(false), 1100);
        }
      }
    } catch (err) {
      console.error("Copy failed:", err);
    } finally {
      setBusy(false);
    }
  };

  const handleSave = async () => {
    if (busy) return;
    setBusy(true);
    try {
      const bytes = await exportPngBytes();
      if (bytes) {
        const ok = await invoke<boolean>("save_edited_image", {
          id: item.id,
          pngBytes: bytes,
        });
        if (ok) {
          setSavedFlash(true);
          onSaved();
          window.setTimeout(() => setSavedFlash(false), 1100);
        }
      }
    } catch (err) {
      console.error("Save failed:", err);
    } finally {
      setBusy(false);
    }
  };

  const selectTool = (next: ToolKind) => {
    if (tool === next && (next === "pen" || next === "highlighter" || next === "shape")) {
      setShowOptions((v) => !v);
    } else {
      setTool(next);
      setShowOptions(next === "pen" || next === "highlighter" || next === "shape");
      if (next !== "crop") setCropRect(null);
    }
  };

  const dims = snapshot ? getBaseSize(snapshot.image) : null;

  return (
    <div className="editor-backdrop" onClick={(e) => e.stopPropagation()}>
      <div className="editor-modal">
        <div className="editor-header">
          <div className="editor-title">
            <span className="editor-title-text">{item.title}</span>
            {dims && (
              <span className="editor-dims">
                {dims.w} × {dims.h}
              </span>
            )}
          </div>
          <div className="editor-header-actions">
            <button
              className="editor-action-btn"
              onClick={handleSave}
              disabled={busy || !snapshot}
              title="Save changes"
            >
              {savedFlash ? <Check size={15} color="#4ade80" /> : <Save size={15} />}
              <span>{savedFlash ? "Saved" : "Save"}</span>
            </button>
            <button
              className="editor-action-btn"
              onClick={handleCopy}
              disabled={busy || !snapshot}
              title="Copy image"
            >
              {copiedFlash ? <Check size={15} color="#38bdf8" /> : <Copy size={15} />}
              <span>{copiedFlash ? "Copied" : "Copy"}</span>
            </button>
            <button className="editor-close-btn" onClick={onClose} title="Close (Esc)">
              <X size={16} />
            </button>
          </div>
        </div>

        <div className="editor-stage">
          {snapshot ? (
            <canvas
              ref={canvasRef}
              className={`editor-canvas tool-${tool}`}
              onPointerDown={handlePointerDown}
              onPointerMove={handlePointerMove}
              onPointerUp={handlePointerUp}
              onPointerCancel={handlePointerUp}
            />
          ) : (
            <div style={{ color: "#94a3b8", fontSize: 13 }}>Loading image...</div>
          )}

          {tool === "crop" && cropRect && cropRect.w > 8 && cropRect.h > 8 && (
            <div className="editor-crop-actions">
              <button className="editor-crop-apply" onClick={applyCrop}>
                <Check size={14} /> Apply Crop
              </button>
              <button className="editor-crop-cancel" onClick={() => setCropRect(null)}>
                <X size={14} /> Cancel
              </button>
            </div>
          )}
        </div>

        <div className="editor-toolbar-wrap">
          {showOptions && (tool === "pen" || tool === "highlighter" || tool === "shape") && (
            <div className="editor-popover">
              {tool === "shape" && (
                <div className="editor-popover-row">
                  <button
                    className={`editor-sub-btn ${shapeKind === "rect" ? "active" : ""}`}
                    onClick={() => setShapeKind("rect")}
                    title="Rectangle"
                  >
                    <Square size={14} />
                  </button>
                  <button
                    className={`editor-sub-btn ${shapeKind === "circle" ? "active" : ""}`}
                    onClick={() => setShapeKind("circle")}
                    title="Circle"
                  >
                    <Circle size={14} />
                  </button>
                  <button
                    className={`editor-sub-btn ${shapeKind === "arrow" ? "active" : ""}`}
                    onClick={() => setShapeKind("arrow")}
                    title="Arrow"
                  >
                    <ArrowUpRight size={14} />
                  </button>
                  <button
                    className={`editor-sub-btn ${shapeKind === "line" ? "active" : ""}`}
                    onClick={() => setShapeKind("line")}
                    title="Line"
                  >
                    <Minus size={14} />
                  </button>
                </div>
              )}

              <div className="editor-popover-row">
                {COLORS.map((c) => (
                  <button
                    key={c}
                    className={`editor-color-dot ${color === c ? "active" : ""}`}
                    style={{ background: c }}
                    onClick={() => setColor(c)}
                    title={c}
                  />
                ))}
              </div>

              <div className="editor-popover-row">
                {SIZES.map((s) => (
                  <button
                    key={s}
                    className={`editor-size-btn ${size === s ? "active" : ""}`}
                    onClick={() => setSize(s)}
                    title={`Size ${s}px`}
                  >
                    <span
                      style={{
                        width: Math.min(16, s + 2),
                        height: Math.min(16, s + 2),
                        borderRadius: "50%",
                        background: "#f8fafc",
                        display: "block",
                      }}
                    />
                  </button>
                ))}
              </div>
            </div>
          )}

          <div className="editor-toolbar">
            <button
              className={`editor-tool-btn ${tool === "pen" ? "active" : ""}`}
              onClick={() => selectTool("pen")}
              title="Pen"
            >
              <Pen size={17} />
            </button>
            <button
              className={`editor-tool-btn ${tool === "highlighter" ? "active" : ""}`}
              onClick={() => selectTool("highlighter")}
              title="Highlighter"
            >
              <Highlighter size={17} />
            </button>
            <button
              className={`editor-tool-btn ${tool === "eraser" ? "active" : ""}`}
              onClick={() => selectTool("eraser")}
              title="Eraser"
            >
              <Eraser size={17} />
            </button>
            <button
              className={`editor-tool-btn ${tool === "shape" ? "active" : ""}`}
              onClick={() => selectTool("shape")}
              title="Shapes"
            >
              <Shapes size={17} />
            </button>

            <div className="editor-divider" />

            <button
              className={`editor-tool-btn ${tool === "crop" ? "active" : ""}`}
              onClick={() => selectTool("crop")}
              title="Crop"
            >
              <Crop size={17} />
            </button>

            <div className="editor-divider" />

            <button
              className="editor-tool-btn"
              onClick={handleUndo}
              disabled={undoStack.length === 0}
              title="Undo (Ctrl+Z)"
            >
              <Undo2 size={17} />
            </button>
            <button
              className="editor-tool-btn"
              onClick={handleRedo}
              disabled={redoStack.length === 0}
              title="Redo (Ctrl+Y)"
            >
              <Redo2 size={17} />
            </button>
          </div>
        </div>
      </div>
    </div>
  );
};
