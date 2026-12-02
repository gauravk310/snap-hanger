import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  Copy,
  ExternalLink,
  FolderOpen,
  Pin,
  PinOff,
  Search,
  StickyNote,
  Trash2,
  X,
} from "lucide-react";
import { HitRect, PeggedItem } from "./types";
import { PeggedCard } from "./components/PeggedCard";
import { HeldView } from "./components/HeldView";
import { ImageEditorModal } from "./components/ImageEditorModal";
import { SettingsView } from "./components/SettingsView";

interface ContextMenuState {
  x: number;
  y: number;
  item: PeggedItem;
}

export const App: React.FC = () => {
  const params = useMemo(() => new URLSearchParams(window.location.search), []);
  const heldId = params.get("held");
  const isSettings = params.get("settings");

  if (heldId) {
    return <HeldView itemId={heldId} />;
  }

  if (isSettings) {
    return <SettingsView />;
  }

  return <LineOverlay />;
};

const LineOverlay: React.FC = () => {
  const [items, setItems] = useState<PeggedItem[]>([]);
  const [revealed, setRevealed] = useState(false);
  const [searchOpen, setSearchOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [matchedIds, setMatchedIds] = useState<string[] | null>(null);
  const [selectedIds, setSelectedIds] = useState<Set<string>>(new Set());
  const [breezeTick, setBreezeTick] = useState(0);
  const [ctxMenu, setCtxMenu] = useState<ContextMenuState | null>(null);
  const [editingNote, setEditingNote] = useState<{ id: string; text: string } | null>(null);
  const [editingImage, setEditingImage] = useState<PeggedItem | null>(null);
  const [imageVersion, setImageVersion] = useState(0);

  const cardRefs = useRef<Map<string, HTMLDivElement>>(new Map());
  const resizeObserverRef = useRef<ResizeObserver | null>(null);
  const searchRef = useRef<HTMLDivElement>(null);
  const searchInputRef = useRef<HTMLInputElement>(null);
  const scrollRef = useRef<HTMLDivElement>(null);

  const loadItems = useCallback(async () => {
    const list = await invoke<PeggedItem[]>("get_items");
    setItems(list);
  }, []);

  const syncHitRects = useCallback(() => {
    const rects: HitRect[] = [];
    cardRefs.current.forEach((el) => {
      const r = el.getBoundingClientRect();
      if (r.width > 0 && r.height > 0) {
        rects.push({ x: r.left, y: r.top, width: r.width, height: r.height });
      }
    });
    if (searchOpen && searchRef.current) {
      const r = searchRef.current.getBoundingClientRect();
      rects.push({ x: r.left, y: r.top, width: r.width, height: r.height });
    }
    invoke("set_hit_rects", { rects });
  }, [searchOpen]);

  useEffect(() => {
    loadItems();
    const u1 = listen("items-updated", () => loadItems());
    const u2 = listen<boolean>("line-revealed", (ev) => {
      setRevealed(true);
      setBreezeTick((t) => t + 1);
      if (ev.payload) {
        setSearchOpen(true);
        invoke("set_search_active", { active: true });
        setTimeout(() => searchInputRef.current?.focus(), 80);
      }
    });
    const u3 = listen("line-hidden", () => {
      setRevealed(false);
      setCtxMenu(null);
      setEditingImage(null);
      setSearchOpen(false);
      setQuery("");
      setMatchedIds(null);
      setSelectedIds(new Set());
      invoke("set_overlay_lock", { locked: false });
    });
    const u4 = listen("ocr-updated", () => {
      if (query.trim()) {
        invoke<string[]>("search_items", { query }).then(setMatchedIds);
      }
    });

    return () => {
      u1.then((f) => f());
      u2.then((f) => f());
      u3.then((f) => f());
      u4.then((f) => f());
    };
  }, [loadItems, query]);

  useEffect(() => {
    const id1 = window.setTimeout(syncHitRects, 60);
    const id2 = window.setTimeout(syncHitRects, 380);
    return () => {
      clearTimeout(id1);
      clearTimeout(id2);
    };
  }, [items, revealed, searchOpen, matchedIds, syncHitRects]);

  useEffect(() => {
    const ro = new ResizeObserver(() => syncHitRects());
    resizeObserverRef.current = ro;
    if (scrollRef.current) ro.observe(scrollRef.current);
    cardRefs.current.forEach((el) => ro.observe(el));
    return () => {
      ro.disconnect();
      resizeObserverRef.current = null;
    };
  }, [syncHitRects]);

  useEffect(() => {
    invoke("set_overlay_lock", { locked: Boolean(ctxMenu || editingNote || editingImage) });
  }, [ctxMenu, editingNote, editingImage]);

  useEffect(() => {
    if (!query.trim()) {
      setMatchedIds(null);
      return;
    }
    invoke<string[]>("search_items", { query }).then(setMatchedIds);
  }, [query, items]);

  // Global key shortcuts while line is active
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (!revealed || editingImage) return;
      if (e.key === "Escape") {
        if (editingNote) {
          setEditingNote(null);
        } else if (ctxMenu) {
          setCtxMenu(null);
        } else if (searchOpen) {
          setSearchOpen(false);
          setQuery("");
          invoke("set_search_active", { active: false });
        } else if (selectedIds.size > 0) {
          setSelectedIds(new Set());
        } else {
          invoke("hide_line_cmd");
        }
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "z") {
        e.preventDefault();
        invoke("undo_delete");
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "c" && selectedIds.size > 0) {
        e.preventDefault();
        invoke("copy_items", { ids: Array.from(selectedIds) });
      } else if ((e.key === "Delete" || e.key === "Backspace") && !searchOpen && !editingNote && selectedIds.size > 0) {
        e.preventDefault();
        invoke("delete_items", { ids: Array.from(selectedIds) });
        setSelectedIds(new Set());
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [revealed, searchOpen, ctxMenu, editingNote, editingImage, selectedIds]);

  const shownItems = useMemo(() => {
    const filtered =
      matchedIds === null ? items : items.filter((it) => matchedIds.includes(it.id));
    const pinned = filtered.filter((i) => i.pinned);
    const loose = filtered.filter((i) => !i.pinned);
    return { pinned, loose };
  }, [items, matchedIds]);

  const registerRef = useCallback((id: string, el: HTMLDivElement | null) => {
    const prev = cardRefs.current.get(id);
    if (prev && prev !== el) {
      resizeObserverRef.current?.unobserve(prev);
    }
    if (el) {
      cardRefs.current.set(id, el);
      resizeObserverRef.current?.observe(el);
    } else {
      cardRefs.current.delete(id);
    }
  }, []);

  const handleSelect = (id: string, shift: boolean) => {
    if (!shift) {
      setSelectedIds(new Set());
      return;
    }
    setSelectedIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const handleLongPress = (id: string) => {
    const it = items.find((i) => i.id === id);
    if (!it) return;
    if (it.kind === "note") {
      setEditingNote({ id: it.id, text: it.previewText ?? it.title });
    } else {
      invoke("markup_item", { id });
    }
  };

  return (
    <div
      className={`line-stage ${revealed ? "revealed" : ""}`}
      onClick={() => setCtxMenu(null)}
      onTransitionEnd={(e) => {
        if (e.target === e.currentTarget && e.propertyName === "transform") {
          syncHitRects();
        }
      }}
    >
      <div className="clothesline-cord" />

      <div
        ref={scrollRef}
        className="line-scroll"
        onScroll={syncHitRects}
        onWheel={(e) => {
          if (scrollRef.current && Math.abs(e.deltaY) > 0) {
            scrollRef.current.scrollLeft += e.deltaY;
          }
        }}
      >
        {shownItems.pinned.map((item) => (
          <PeggedCard
            key={item.id}
            item={item}
            selected={selectedIds.has(item.id)}
            breezeTick={breezeTick}
            imageVersion={imageVersion}
            onSelect={handleSelect}
            onCopy={(id) => invoke("copy_item", { id })}
            onOpenEditor={(it) => setEditingImage(it)}
            onDoubleClick={(id) => invoke("open_item", { id })}
            onLongPress={handleLongPress}
            onDelete={(id) => invoke("delete_items", { ids: [id] })}
            onUnpin={(id) => invoke("toggle_pin", { id })}
            onContextMenu={(e, it) => setCtxMenu({ x: e.clientX, y: e.clientY, item: it })}
            registerRef={registerRef}
          />
        ))}

        {shownItems.pinned.length > 0 && shownItems.loose.length > 0 && (
          <div className="knot-divider" title="Pinned items stay left of the knot">
            <div className="knot-bead" />
          </div>
        )}

        {shownItems.loose.map((item) => (
          <PeggedCard
            key={item.id}
            item={item}
            selected={selectedIds.has(item.id)}
            breezeTick={breezeTick}
            imageVersion={imageVersion}
            onSelect={handleSelect}
            onCopy={(id) => invoke("copy_item", { id })}
            onOpenEditor={(it) => setEditingImage(it)}
            onDoubleClick={(id) => invoke("open_item", { id })}
            onLongPress={handleLongPress}
            onDelete={(id) => invoke("delete_items", { ids: [id] })}
            onUnpin={(id) => invoke("toggle_pin", { id })}
            onContextMenu={(e, it) => setCtxMenu({ x: e.clientX, y: e.clientY, item: it })}
            registerRef={registerRef}
          />
        ))}

        {shownItems.pinned.length === 0 && shownItems.loose.length === 0 && (
          <div className="empty-pill">
            {query ? "No matching items on the line" : "Take a screenshot or copy something to hang it here"}
          </div>
        )}
      </div>

      {searchOpen && (
        <div className="search-bar-wrap" ref={searchRef}>
          <div className="search-bar">
            <Search size={15} opacity={0.75} />
            <input
              ref={searchInputRef}
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  const newest =
                    shownItems.loose[shownItems.loose.length - 1] ??
                    shownItems.pinned[shownItems.pinned.length - 1];
                  if (newest) {
                    invoke("copy_item", { id: newest.id });
                    invoke("hide_line_cmd");
                  }
                }
              }}
              placeholder="Search screenshots, notes, and links..."
            />
            {query && (
              <button
                onClick={() => setQuery("")}
                style={{ background: "none", border: "none", color: "#94a3b8", cursor: "pointer" }}
              >
                <X size={14} />
              </button>
            )}
          </div>
        </div>
      )}

      {ctxMenu && (
        <div
          className="context-menu"
          style={{ left: Math.min(ctxMenu.x, window.innerWidth - 190), top: Math.min(ctxMenu.y, 140) }}
          onClick={(e) => e.stopPropagation()}
        >
          <button
            className="context-item"
            onClick={() => {
              invoke("copy_item", { id: ctxMenu.item.id });
              setCtxMenu(null);
            }}
          >
            <Copy size={14} /> Copy
          </button>
          <button
            className="context-item"
            onClick={() => {
              invoke("toggle_pin", { id: ctxMenu.item.id });
              setCtxMenu(null);
            }}
          >
            {ctxMenu.item.pinned ? <PinOff size={14} /> : <Pin size={14} />}
            {ctxMenu.item.pinned ? "Unpin" : "Pin to Line"}
          </button>
          <button
            className="context-item"
            onClick={() => {
              invoke("detach_held_window", { id: ctxMenu.item.id });
              setCtxMenu(null);
            }}
          >
            <StickyNote size={14} /> Hold on Screen
          </button>
          <button
            className="context-item"
            onClick={() => {
              invoke("open_item", { id: ctxMenu.item.id });
              setCtxMenu(null);
            }}
          >
            <ExternalLink size={14} /> Open
          </button>
          <button
            className="context-item"
            onClick={() => {
              invoke("reveal_item", { id: ctxMenu.item.id });
              setCtxMenu(null);
            }}
          >
            <FolderOpen size={14} /> Show in Explorer
          </button>
          <button
            className="context-item danger"
            onClick={() => {
              invoke("delete_items", { ids: [ctxMenu.item.id] });
              setCtxMenu(null);
            }}
          >
            <Trash2 size={14} /> Delete
          </button>
        </div>
      )}

      {editingNote && (
        <div
          style={{
            position: "fixed",
            inset: 0,
            background: "rgba(0,0,0,0.35)",
            display: "flex",
            alignItems: "center",
            justifyContent: "center",
            zIndex: 110,
            pointerEvents: "auto",
          }}
          onClick={() => setEditingNote(null)}
        >
          <div
            style={{
              width: 380,
              padding: 14,
              borderRadius: 14,
              background: "rgba(15, 23, 42, 0.94)",
              border: "1px solid rgba(255,255,255,0.22)",
              display: "flex",
              flexDirection: "column",
              gap: 10,
            }}
            onClick={(e) => e.stopPropagation()}
          >
            <textarea
              autoFocus
              value={editingNote.text}
              onChange={(e) => setEditingNote({ ...editingNote, text: e.target.value })}
              rows={6}
              style={{
                width: "100%",
                borderRadius: 8,
                padding: 8,
                background: "rgba(255,255,255,0.08)",
                color: "#f8fafc",
                border: "1px solid rgba(255,255,255,0.18)",
                resize: "vertical",
                fontFamily: "inherit",
              }}
            />
            <div style={{ display: "flex", justifyContent: "flex-end", gap: 8 }}>
              <button
                onClick={() => setEditingNote(null)}
                style={{ padding: "5px 12px", borderRadius: 8, border: "none", background: "rgba(255,255,255,0.12)", color: "#fff", cursor: "pointer" }}
              >
                Cancel
              </button>
              <button
                onClick={async () => {
                  await invoke("update_note_text", { id: editingNote.id, newText: editingNote.text });
                  setEditingNote(null);
                }}
                style={{ padding: "5px 12px", borderRadius: 8, border: "none", background: "#0284c7", color: "#fff", cursor: "pointer" }}
              >
                Save
              </button>
            </div>
          </div>
        </div>
      )}
      {editingImage && (
        <ImageEditorModal
          item={editingImage}
          onClose={() => setEditingImage(null)}
          onSaved={() => setImageVersion((v) => v + 1)}
        />
      )}
    </div>
  );
};
