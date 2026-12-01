import React, { useEffect, useRef, useState } from "react";
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { X, Copy, Check } from "lucide-react";
import { PeggedItem } from "../types";

export const HeldView: React.FC<{ itemId: string }> = ({ itemId }) => {
  const [item, setItem] = useState<PeggedItem | null>(null);
  const [copiedFlash, setCopiedFlash] = useState(false);
  const copyTimer = useRef<number | null>(null);

  useEffect(() => {
    invoke<PeggedItem[]>("get_items").then((all) => {
      setItem(all.find((i) => i.id === itemId) ?? null);
    });
    return () => {
      if (copyTimer.current !== null) clearTimeout(copyTimer.current);
    };
  }, [itemId]);

  if (!item) return null;

  const handleCopy = () => {
    invoke("copy_item", { id: item.id });
    setCopiedFlash(true);
    if (copyTimer.current !== null) clearTimeout(copyTimer.current);
    copyTimer.current = window.setTimeout(() => setCopiedFlash(false), 950);
  };

  return (
    <div
      data-tauri-drag-region
      style={{
        width: "100%",
        height: "100%",
        padding: 10,
        borderRadius: 16,
        background: "rgba(15, 23, 42, 0.86)",
        backdropFilter: "blur(24px)",
        border: "1px solid rgba(255, 255, 255, 0.24)",
        boxShadow: "0 16px 40px rgba(0, 0, 0, 0.55)",
        display: "flex",
        flexDirection: "column",
        gap: 8,
        color: "#f8fafc",
      }}
    >
      <div
        data-tauri-drag-region
        style={{ display: "flex", alignItems: "center", justifyContent: "space-between", cursor: "grab" }}
      >
        <span style={{ fontSize: 11.5, fontWeight: 600, opacity: 0.85, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
          {item.title}
        </span>
        <div style={{ display: "flex", gap: 6 }}>
          <button
            onClick={handleCopy}
            title="Copy"
            style={{
              background: "rgba(255,255,255,0.12)",
              border: "none",
              borderRadius: 6,
              color: "#fff",
              padding: "3px 6px",
              cursor: "pointer",
            }}
          >
            {copiedFlash ? <Check size={12} /> : <Copy size={12} />}
          </button>
          <button
            onClick={() => invoke("release_held_window", { id: item.id })}
            title="Return to line"
            style={{
              background: "rgba(239,68,68,0.3)",
              border: "none",
              borderRadius: 6,
              color: "#fff",
              padding: "3px 6px",
              cursor: "pointer",
            }}
          >
            <X size={12} />
          </button>
        </div>
      </div>

      <div style={{ flex: 1, overflow: "auto", borderRadius: 10 }}>
        {item.kind === "image" ? (
          <div className="held-image-wrap">
            <img
              className="held-image"
              src={convertFileSrc(item.path)}
              alt={item.title}
              draggable={false}
            />
            <button
              type="button"
              className={`held-image-hover ${copiedFlash ? "copied" : ""}`}
              onClick={handleCopy}
              title="Copy image"
            >
              {copiedFlash ? <Check size={14} /> : <Copy size={14} />}
              <span>{copiedFlash ? "Copied" : "Copy"}</span>
            </button>
          </div>
        ) : (
          <div
            style={{
              padding: 10,
              fontSize: 12.5,
              lineHeight: 1.45,
              whiteSpace: "pre-wrap",
              userSelect: "text",
              WebkitUserSelect: "text",
              background: "rgba(255,255,255,0.06)",
              borderRadius: 8,
              height: "100%",
              overflow: "auto",
            }}
          >
            {item.previewText ?? item.url ?? item.title}
          </div>
        )}
      </div>
    </div>
  );
};
