import React, { useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { Play, X, PinOff, CheckCircle2, Copy, Check } from "lucide-react";
import { PeggedItem } from "../types";
import { Clothespin } from "./Clothespin";
import { NoteCard } from "./NoteCard";

interface Props {
  item: PeggedItem;
  selected: boolean;
  breezeTick: number;
  imageVersion?: number;
  onSelect: (id: string, shift: boolean) => void;
  onCopy: (id: string) => void;
  onOpenEditor?: (item: PeggedItem) => void;
  onDoubleClick: (id: string) => void;
  onLongPress: (id: string) => void;
  onDelete: (id: string) => void;
  onUnpin: (id: string) => void;
  onContextMenu: (e: React.MouseEvent, item: PeggedItem) => void;
  registerRef: (id: string, el: HTMLDivElement | null) => void;
}

export const PeggedCard: React.FC<Props> = ({
  item,
  selected,
  breezeTick,
  imageVersion = 0,
  onSelect,
  onCopy,
  onOpenEditor,
  onDoubleClick,
  onLongPress,
  onDelete,
  onUnpin,
  onContextMenu,
  registerRef,
}) => {
  const [pressing, setPressing] = useState(false);
  const [nudged, setNudged] = useState(false);
  const [copiedFlash, setCopiedFlash] = useState(false);
  const [falling, setFalling] = useState(false);
  const pressTimer = useRef<number | null>(null);
  const longPressed = useRef(false);

  const baseImgSrc =
    item.kind === "image" ? convertFileSrc(item.thumbPath ?? item.path) : undefined;
  const imgSrc = baseImgSrc
    ? imageVersion > 0
      ? `${baseImgSrc}?v=${imageVersion}`
      : baseImgSrc
    : undefined;

  const handleMouseDown = (e: React.MouseEvent) => {
    if (e.button !== 0) return;
    longPressed.current = false;
    setPressing(true);
    pressTimer.current = window.setTimeout(() => {
      longPressed.current = true;
      setPressing(false);
      onLongPress(item.id);
    }, 450);
  };

  const cancelPress = () => {
    setPressing(false);
    if (pressTimer.current !== null) {
      clearTimeout(pressTimer.current);
      pressTimer.current = null;
    }
  };

  const triggerCopy = () => {
    onSelect(item.id, false);
    onCopy(item.id);
    setNudged(true);
    setCopiedFlash(true);
    window.setTimeout(() => setNudged(false), 340);
    window.setTimeout(() => setCopiedFlash(false), 950);
  };

  const handleClick = (e: React.MouseEvent) => {
    if (longPressed.current) return;
    if (e.shiftKey) {
      onSelect(item.id, true);
      return;
    }
    onSelect(item.id, false);
    if (item.kind === "image" && onOpenEditor) {
      onOpenEditor(item);
    }
  };

  return (
    <div
      ref={(el) => registerRef(item.id, el)}
      className={[
        "pegged-wrapper",
        pressing ? "pressing" : "",
        nudged ? "nudged" : "",
        selected ? "selected" : "",
        item.held ? "held" : "",
        falling ? "falling" : "",
        breezeTick > 0 ? "breeze" : "",
      ]
        .filter(Boolean)
        .join(" ")}
      style={{ "--tilt": `${item.tilt.toFixed(2)}deg`, transform: `rotate(${item.tilt.toFixed(2)}deg)` } as React.CSSProperties}
      onMouseDown={handleMouseDown}
      onMouseUp={cancelPress}
      onMouseLeave={cancelPress}
      onClick={handleClick}
      onDoubleClick={() => {
        if (item.kind !== "image") onDoubleClick(item.id);
      }}
      onContextMenu={(e) => {
        e.preventDefault();
        onContextMenu(e, item);
      }}
    >
      <Clothespin pinned={item.pinned} />

      <div className="glass-card">
        <button
          className="corner-btn copy-btn"
          title="Copy"
          onMouseDown={(e) => e.stopPropagation()}
          onClick={(e) => {
            e.stopPropagation();
            triggerCopy();
          }}
        >
          {copiedFlash ? <Check size={11} /> : <Copy size={11} />}
        </button>

        <button
          className="corner-btn"
          title={item.pinned ? "Unpin" : "Remove"}
          onMouseDown={(e) => e.stopPropagation()}
          onClick={(e) => {
            e.stopPropagation();
            if (item.pinned) {
              onUnpin(item.id);
            } else if (!falling) {
              setFalling(true);
              window.setTimeout(() => onDelete(item.id), 570);
            }
          }}
        >
          {item.pinned ? <PinOff size={11} /> : <X size={12} />}
        </button>

        {selected && (
          <div style={{ position: "absolute", bottom: 6, right: 6, zIndex: 4, color: "#38bdf8" }}>
            <CheckCircle2 size={17} fill="#0f172a" />
          </div>
        )}

        {item.kind === "image" && imgSrc && (
          <img className="card-media" src={imgSrc} alt={item.title} draggable={false} />
        )}

        {item.kind === "video" && (
          <div
            className="card-media"
            style={{
              width: 190,
              height: 120,
              display: "flex",
              flexDirection: "column",
              alignItems: "center",
              justifyContent: "center",
              gap: 6,
              color: "#e2e8f0",
              background: "linear-gradient(145deg, rgba(15,23,42,0.85), rgba(51,65,85,0.75))",
            }}
          >
            <div
              style={{
                width: 34,
                height: 34,
                borderRadius: "50%",
                background: "rgba(255,255,255,0.16)",
                display: "flex",
                alignItems: "center",
                justifyContent: "center",
              }}
            >
              <Play size={15} fill="currentColor" />
            </div>
            <span style={{ fontSize: 11, maxWidth: 165, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
              {item.title}
            </span>
          </div>
        )}

        {(item.kind === "note" || item.kind === "link") && <NoteCard item={item} />}

        {copiedFlash && <div className="copied-pill">Copied</div>}
      </div>
    </div>
  );
};
