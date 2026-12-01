import React from "react";
import { Globe, FileText } from "lucide-react";
import { PeggedItem } from "../types";

export const NoteCard: React.FC<{ item: PeggedItem }> = ({ item }) => {
  if (item.kind === "link") {
    return (
      <div
        style={{
          width: 176,
          height: 122,
          borderRadius: 9,
          padding: "12px",
          background: "linear-gradient(155deg, rgba(15, 23, 42, 0.85), rgba(30, 58, 138, 0.65))",
          color: "#f8fafc",
          display: "flex",
          flexDirection: "column",
          justifyContent: "space-between",
          overflow: "hidden",
        }}
      >
        <div style={{ display: "flex", alignItems: "center", gap: 6, color: "#7dd3fc" }}>
          <Globe size={14} />
          <span style={{ fontSize: 11.5, fontWeight: 600, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
            {item.title}
          </span>
        </div>
        <div
          style={{
            fontSize: 11,
            lineHeight: 1.35,
            color: "rgba(226, 232, 240, 0.8)",
            wordBreak: "break-all",
            display: "-webkit-box",
            WebkitLineClamp: 4,
            WebkitBoxOrient: "vertical",
            overflow: "hidden",
          }}
        >
          {item.url ?? item.previewText}
        </div>
      </div>
    );
  }

  const lines = (item.previewText ?? item.title).split("\n");
  const titleLine = lines[0] || "Note";
  const body = lines.slice(1).join("\n").trim();

  return (
    <div
      style={{
        width: 172,
        height: 132,
        borderRadius: 9,
        padding: "10px 11px",
        background: "linear-gradient(180deg, #fefce8 0%, #fef9c3 100%)",
        color: "#1e293b",
        display: "flex",
        flexDirection: "column",
        gap: 4,
        overflow: "hidden",
        boxShadow: "inset 0 2px 0 rgba(250, 204, 21, 0.65)",
      }}
    >
      <div style={{ display: "flex", alignItems: "center", gap: 5, borderBottom: "1px solid rgba(148, 163, 184, 0.35)", paddingBottom: 4 }}>
        <FileText size={12} color="#ca8a04" />
        <span style={{ fontSize: 11.5, fontWeight: 700, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
          {titleLine}
        </span>
      </div>
      <div
        style={{
          fontSize: 10.5,
          lineHeight: 1.38,
          color: "#334155",
          whiteSpace: "pre-wrap",
          overflow: "hidden",
          fontFamily: body.includes("`") || body.includes("{") ? "Consolas, monospace" : "inherit",
        }}
      >
        {body || titleLine}
      </div>
    </div>
  );
};
